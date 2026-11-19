mod discovery;
mod linking;
mod pairing;

use std::collections::HashMap;
use std::collections::HashSet;
use std::net::SocketAddr;
use std::time::Duration;
use std::time::Instant;

use mars_link_proto::BeaconInbox;
use mars_link_proto::Identity;
use mars_link_proto::PublicKey;
use mars_link_proto::RecordReader;
use serde::Serialize;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::sync::oneshot;
use tokio::time;
use zbus::Connection;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::Type;

use crate::beacon_sockets::BeaconSockets;
use crate::bus::OBJECT_PATH;
use crate::connections::Dialed;
use crate::link_task::Link;
use crate::link_task::LinkId;
use crate::networks::LocalNetwork;
use crate::pairing_window::JoinAttempt;
use crate::pairing_window::PairingWindow;
use crate::store::Pair;
use crate::store::Store;

const IDLE_WAKE: Duration = Duration::from_hours(1);

pub(crate) enum HubEvent {
    NetworksChanged,
    Datagram {
        bytes: Vec<u8>,
        from: SocketAddr,
    },
    Initiation {
        stream: TcpStream,
        records: RecordReader,
        from: SocketAddr,
        initiation: Vec<u8>,
    },
    Dialed(Dialed),
    DialFailed {
        peer: PublicKey,
    },
    Message {
        peer: PublicKey,
        message: Vec<u8>,
    },
    LinkClosed {
        peer: PublicKey,
        id: LinkId,
    },
    JoinRequested(Box<JoinAttempt>),
    PairingExpired,
    Command(Command),
}

pub(crate) enum Command {
    Devices(oneshot::Sender<Vec<DeviceView>>),
    StartPairing(oneshot::Sender<Result<String, PairingUnavailable>>),
    AnswerPairing {
        accept: bool,
        reply: oneshot::Sender<bool>,
    },
    CancelPairing(oneshot::Sender<()>),
    Forget {
        key: PublicKey,
        reply: oneshot::Sender<bool>,
    },
    Ping {
        key: PublicKey,
        reply: oneshot::Sender<bool>,
    },
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum PairingUnavailable {
    #[error("the laptop is on no local network")]
    NoNetwork,
    #[error("no free port to listen on: {0}")]
    NoPort(std::io::Error),
}

#[derive(Serialize, Type)]
pub(crate) struct DeviceView {
    key: String,
    name: String,
    linked: bool,
    address: String,
}

pub(crate) struct HubParts {
    pub(crate) identity: Identity,
    pub(crate) store: Store,
    pub(crate) pairs: Vec<Pair>,
    pub(crate) link_port: u16,
    pub(crate) beacon_sockets: BeaconSockets,
    pub(crate) bus: Connection,
    pub(crate) events: mpsc::Sender<HubEvent>,
}

pub(crate) struct Hub {
    identity: Identity,
    store: Store,
    pairs: Vec<Pair>,
    links: HashMap<PublicKey, Link>,
    dialing: HashSet<PublicKey>,
    next_link_id: u64,
    inbox: BeaconInbox,
    beacon_sockets: BeaconSockets,
    link_port: u16,
    networks: Vec<LocalNetwork>,
    announcing: discovery::Announcing,
    pairing: Option<PairingWindow>,
    bus: Connection,
    events: mpsc::Sender<HubEvent>,
}

impl Hub {
    pub(crate) fn new(parts: HubParts) -> Self {
        Self {
            identity: parts.identity,
            store: parts.store,
            pairs: parts.pairs,
            links: HashMap::new(),
            dialing: HashSet::new(),
            next_link_id: 0,
            inbox: BeaconInbox::default(),
            beacon_sockets: parts.beacon_sockets,
            link_port: parts.link_port,
            networks: Vec::new(),
            announcing: discovery::Announcing::default(),
            pairing: None,
            bus: parts.bus,
            events: parts.events,
        }
    }

    pub(crate) async fn run(mut self, mut events: mpsc::Receiver<HubEvent>) {
        self.refresh_beacon_ports();
        self.refresh_networks();
        loop {
            let wake = self.next_wake();
            tokio::select! {
                event = events.recv() => {
                    let Some(event) = event else { return };
                    self.handle(event).await;
                }
                () = time::sleep_until(wake.into()) => self.on_wake(),
            }
        }
    }

    async fn handle(&mut self, event: HubEvent) {
        match event {
            HubEvent::NetworksChanged => self.refresh_networks(),
            HubEvent::Datagram { bytes, from } => self.on_datagram(&bytes, from),
            HubEvent::Initiation {
                stream,
                records,
                from,
                initiation,
            } => self.on_initiation(stream, records, from, &initiation).await,
            HubEvent::Dialed(dialed) => self.on_dialed(dialed).await,
            HubEvent::DialFailed { peer } => {
                self.dialing.remove(&peer);
            }
            HubEvent::Message { peer, message } => self.on_message(peer, &message).await,
            HubEvent::LinkClosed { peer, id } => self.on_link_closed(peer, id).await,
            HubEvent::JoinRequested(attempt) => self.on_join_requested(*attempt).await,
            HubEvent::PairingExpired => self.end_pairing().await,
            HubEvent::Command(command) => self.on_command(command).await,
        }
    }

    async fn on_command(&mut self, command: Command) {
        match command {
            Command::Devices(reply) => {
                reply.send(self.device_views()).ok();
            }
            Command::StartPairing(reply) => {
                reply.send(self.start_pairing().await).ok();
            }
            Command::AnswerPairing { accept, reply } => {
                reply.send(self.answer_pairing(accept).await).ok();
            }
            Command::CancelPairing(reply) => {
                self.end_pairing().await;
                reply.send(()).ok();
            }
            Command::Forget { key, reply } => {
                reply.send(self.forget(key).await).ok();
            }
            Command::Ping { key, reply } => {
                reply.send(self.ping(key)).ok();
            }
        }
    }

    fn next_wake(&self) -> Instant {
        let now = Instant::now();
        [
            self.announcing.next_at(),
            self.next_rekey_at(),
            Some(discovery::next_utc_midnight(now)),
        ]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(now + IDLE_WAKE)
    }

    fn on_wake(&mut self) {
        let now = Instant::now();
        self.refresh_beacon_ports();
        if self.announcing.next_at().is_some_and(|at| at <= now) {
            self.announce();
        }
        self.rekey_due_links(now);
    }

    fn device_views(&self) -> Vec<DeviceView> {
        self.pairs
            .iter()
            .map(|pair| DeviceView {
                key: pair.key.to_string(),
                name: pair.name.clone(),
                linked: self.links.contains_key(&pair.key),
                address: pair
                    .last_address
                    .map(|address| address.to_string())
                    .unwrap_or_default(),
            })
            .collect()
    }

    fn save_pairs(&self) {
        if let Err(error) = self.store.save_pairs(&self.pairs) {
            log::error!("couldn't save the paired devices: {error}");
        }
    }

    async fn emit<F, Fut>(&self, signal: F)
    where
        F: FnOnce(SignalEmitter<'static>) -> Fut,
        Fut: Future<Output = zbus::Result<()>>,
    {
        let emitter = SignalEmitter::new(&self.bus, OBJECT_PATH)
            .expect("the object path is valid")
            .into_owned();
        if let Err(error) = signal(emitter).await {
            log::debug!("a D-Bus signal was not sent: {error}");
        }
    }
}
