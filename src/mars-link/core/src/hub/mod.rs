mod direct_group;
mod discovery;
mod joining;
mod linking;
mod pairing;

use std::collections::HashMap;
use std::collections::HashSet;
use std::net::SocketAddr;
use std::time::Duration;
use std::time::Instant;
use std::time::SystemTime;

use mars_link_proto::BeaconInbox;
use mars_link_proto::DirectGroup;
use mars_link_proto::Identity;
use mars_link_proto::PairingCode;
use mars_link_proto::PublicKey;
use serde::Serialize;
use tokio::sync::OwnedSemaphorePermit;
use tokio::sync::mpsc;
use tokio::sync::oneshot;
use tokio::time;

pub use self::joining::JoinFailed;
use self::joining::Joined;
use crate::beacon_sockets::BeaconSockets;
use crate::carrier::Carrier;
use crate::carrier::Via;
use crate::connections::Dialed;
use crate::connections::Initiation;
use crate::connections::LinkReply;
use crate::lane::Lane;
use crate::lane::LaneKind;
use crate::link_task::Link;
use crate::link_task::LinkId;
use crate::networks::LocalNetwork;
use crate::notices::NoticeSender;
use crate::pairing_window::JoinAttempt;
use crate::pairing_window::PairingWindow;
use crate::store::Group;
use crate::store::Pair;
use crate::store::Store;

const IDLE_WAKE: Duration = Duration::from_hours(1);

pub(crate) enum HubEvent {
    NetworksChanged,
    Datagram {
        bytes: Vec<u8>,
        from: SocketAddr,
    },
    Initiation(Initiation),
    Dialed(Dialed),
    DialFailed {
        peer: PublicKey,
        via: Via,
    },
    Message {
        peer: PublicKey,
        message: Vec<u8>,
        room: OwnedSemaphorePermit,
    },
    LinkClosed {
        peer: PublicKey,
        via: Via,
        id: LinkId,
    },
    JoinRequested(Box<JoinAttempt>),
    JoinWithdrawn {
        from: SocketAddr,
    },
    PairingExpired,
    Joined(Joined),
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
    PairingClosesAt(oneshot::Sender<Option<SystemTime>>),
    Join {
        code: PairingCode,
        description: Vec<u8>,
        reply: oneshot::Sender<Result<DeviceView, JoinFailed>>,
    },
    Forget {
        key: PublicKey,
        reply: oneshot::Sender<bool>,
    },
    Send {
        key: PublicKey,
        message: Vec<u8>,
        reply: oneshot::Sender<bool>,
    },
    Lane {
        key: PublicKey,
        kind: LaneKind,
        reply: oneshot::Sender<Option<Lane>>,
    },
    OpenCable {
        peer: PublicKey,
        carrier: Carrier,
        reply: LinkReply,
    },
}

#[derive(Debug)]
pub enum Notice {
    DevicesChanged,
    PairingRequest {
        name: String,
        device: PublicKey,
        description: Vec<u8>,
    },
    PairingEnded,
    PairingCodeChanged {
        code: String,
    },
    Message {
        peer: PublicKey,
        message: Vec<u8>,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum PairingUnavailable {
    #[error("this machine is on no local network")]
    NoNetwork,
    #[error("no free port to listen on: {0}")]
    NoPort(std::io::Error),
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    pub key: String,
    pub name: String,
    pub via: Option<Via>,
    pub address: String,
    pub presence: String,
    pub direct_group: Option<Group>,
}

pub(crate) struct HubParts {
    pub(crate) identity: Identity,
    pub(crate) name: String,
    pub(crate) store: Store,
    pub(crate) pairs: Vec<Pair>,
    pub(crate) link_port: u16,
    pub(crate) beacon_sockets: BeaconSockets,
    pub(crate) direct_group: Option<DirectGroup>,
    pub(crate) notices: NoticeSender,
    pub(crate) events: mpsc::Sender<HubEvent>,
}

pub(crate) struct Hub {
    identity: Identity,
    name: String,
    store: Store,
    pairs: Vec<Pair>,
    links: HashMap<(PublicKey, Via), Link>,
    dialing: HashSet<PublicKey>,
    next_link_id: u64,
    inbox: BeaconInbox,
    beacon_sockets: BeaconSockets,
    link_port: u16,
    direct_group: Option<DirectGroup>,
    networks: Vec<LocalNetwork>,
    announcing: discovery::Announcing,
    pairing: Option<PairingWindow>,
    notices: NoticeSender,
    events: mpsc::Sender<HubEvent>,
}

impl Hub {
    pub(crate) fn new(parts: HubParts) -> Self {
        Self {
            identity: parts.identity,
            name: parts.name,
            store: parts.store,
            pairs: parts.pairs,
            links: HashMap::new(),
            dialing: HashSet::new(),
            next_link_id: 0,
            inbox: BeaconInbox::default(),
            beacon_sockets: parts.beacon_sockets,
            link_port: parts.link_port,
            direct_group: parts.direct_group,
            networks: Vec::new(),
            announcing: discovery::Announcing::default(),
            pairing: None,
            notices: parts.notices,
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
                    self.handle(event);
                }
                () = time::sleep_until(wake.into()) => self.on_wake(),
            }
        }
    }

    fn handle(&mut self, event: HubEvent) {
        match event {
            HubEvent::NetworksChanged => {
                self.refresh_networks();
                self.refresh_pairing_code();
            }
            HubEvent::Datagram { bytes, from } => self.on_datagram(&bytes, from),
            HubEvent::Initiation(initiation) => self.on_initiation(initiation),
            HubEvent::Dialed(dialed) => self.on_dialed(dialed),
            HubEvent::DialFailed { peer, via } => {
                if via == Via::Network {
                    self.dialing.remove(&peer);
                }
            }
            HubEvent::Message {
                peer,
                message,
                room,
            } => self.on_message(peer, message, room),
            HubEvent::LinkClosed { peer, via, id } => self.on_link_closed(peer, via, id),
            HubEvent::JoinRequested(attempt) => self.on_join_requested(*attempt),
            HubEvent::JoinWithdrawn { from } => self.on_join_withdrawn(from),
            HubEvent::PairingExpired => self.end_pairing(),
            HubEvent::Joined(joined) => self.on_joined(joined),
            HubEvent::Command(command) => self.on_command(command),
        }
    }

    fn on_command(&mut self, command: Command) {
        match command {
            Command::Devices(reply) => {
                reply.send(self.device_views()).ok();
            }
            Command::StartPairing(reply) => {
                reply.send(self.start_pairing()).ok();
            }
            Command::AnswerPairing { accept, reply } => {
                reply.send(self.answer_pairing(accept)).ok();
            }
            Command::CancelPairing(reply) => {
                self.end_pairing();
                reply.send(()).ok();
            }
            Command::PairingClosesAt(reply) => {
                let closes_at = self.pairing.as_ref().map(|window| window.closes_at);
                reply.send(closes_at).ok();
            }
            Command::Join {
                code,
                description,
                reply,
            } => self.join(code, description, reply),
            Command::Forget { key, reply } => {
                reply.send(self.forget(key)).ok();
            }
            Command::Send {
                key,
                message,
                reply,
            } => {
                reply.send(self.send(key, message)).ok();
            }
            Command::Lane { key, kind, reply } => {
                reply.send(self.lane(key, kind)).ok();
            }
            Command::OpenCable {
                peer,
                carrier,
                reply,
            } => self.open_cable(peer, carrier, reply),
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
        self.pairs.iter().map(|pair| self.view(pair)).collect()
    }

    fn view(&self, pair: &Pair) -> DeviceView {
        DeviceView {
            key: pair.key.to_string(),
            name: pair.name.clone(),
            via: self.linked_via(pair.key),
            address: pair
                .last_address
                .map(|address| address.to_string())
                .unwrap_or_default(),
            presence: pair.key.presence_id().to_string(),
            direct_group: pair.direct_group.clone(),
        }
    }

    fn pair(&self, key: PublicKey) -> Option<&Pair> {
        self.pairs.iter().find(|pair| pair.key == key)
    }

    fn save_pairs(&self) {
        if let Err(error) = self.store.save_pairs(&self.pairs) {
            log::error!("couldn't save the paired devices: {error}");
        }
    }

    fn notify(&self, notice: Notice) {
        self.notices.send(notice);
    }
}
