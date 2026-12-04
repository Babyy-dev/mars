use std::io;
use std::path::PathBuf;
use std::time::SystemTime;

use mars_link_proto::DirectGroup;
use mars_link_proto::PairingCode;
use mars_link_proto::PresenceId;
use mars_link_proto::PublicKey;
use tokio::sync::mpsc;
use tokio::sync::oneshot;

use crate::beacon_sockets::BeaconSockets;
use crate::carrier::Carrier;
use crate::carrier::Route;
use crate::connections::LinkFailed;
use crate::connections::Listening;
use crate::connections::accept_cable_initiation;
use crate::connections::read_bluetooth_opening;
use crate::connections::spawn_listener;
use crate::hub::Command;
use crate::hub::DeviceView;
use crate::hub::Hub;
use crate::hub::HubEvent;
use crate::hub::HubParts;
use crate::hub::JoinFailed;
use crate::hub::PairingUnavailable;
use crate::lane::Lane;
use crate::lane::LaneKind;
use crate::notices::Notices;
use crate::notices::notice_queue;
use crate::ports::bind_in_link_ports;
use crate::store::Store;
use crate::store::StoreError;
use crate::subnets::KnownSubnets;

const EVENT_QUEUE: usize = 256;

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("no free TCP port in the link range: {0}")]
    NoPort(io::Error),
    #[error("can't open a UDP socket for beacons: {0}")]
    Beacons(io::Error),
}

#[derive(Debug, thiserror::Error)]
#[error("mars-link is stopping")]
pub struct Stopped;

pub struct NodeConfig {
    pub state_dir: PathBuf,
    pub name: String,
    pub direct_group: Option<DirectGroup>,
}

pub struct Node {
    hub: Hub,
    queue: mpsc::Receiver<HubEvent>,
    _listening: Listening,
}

#[derive(Clone)]
pub struct NodeHandle {
    events: mpsc::Sender<HubEvent>,
    me: PublicKey,
}

impl Node {
    pub fn start(config: NodeConfig) -> Result<(Self, NodeHandle, Notices), StartError> {
        let store = Store::open(config.state_dir)?;
        let identity = store.identity()?;
        let pairs = store.pairs()?;
        let known_subnets = store.known_subnets().unwrap_or_else(|error| {
            log::warn!("starting with no networks devices were seen on: {error}");
            KnownSubnets::default()
        });
        let (events, queue) = mpsc::channel(EVENT_QUEUE);
        let (notices, noticed) = notice_queue();
        let listener = bind_in_link_ports().map_err(StartError::NoPort)?;
        let link_port = listener.local_addr().map_err(StartError::NoPort)?.port();
        let me = identity.public();
        log::info!("{me} listening on TCP {link_port}");
        let listening = spawn_listener(listener, events.clone());
        let beacon_sockets = BeaconSockets::open(events.clone()).map_err(StartError::Beacons)?;
        let hub = Hub::new(HubParts {
            identity,
            name: config.name,
            store,
            pairs,
            link_port,
            beacon_sockets,
            known_subnets,
            direct_group: config.direct_group,
            notices,
            events: events.clone(),
        });
        let node = Self {
            hub,
            queue,
            _listening: listening,
        };
        Ok((node, NodeHandle { events, me }, noticed))
    }

    pub async fn run(self) {
        self.hub.run(self.queue).await;
    }

    #[cfg(test)]
    pub(crate) fn rig(&mut self, rig: crate::hub::Rig) {
        self.hub.rig(rig);
    }
}

impl NodeHandle {
    #[must_use]
    pub fn public_key(&self) -> PublicKey {
        self.me
    }

    #[must_use]
    pub fn presence_id(&self) -> PresenceId {
        self.me.presence_id()
    }

    pub async fn devices(&self) -> Result<Vec<DeviceView>, Stopped> {
        self.ask(Command::Devices).await
    }

    pub async fn device(&self, key: &str) -> Result<Option<DeviceView>, Stopped> {
        let devices = self.devices().await?;
        Ok(devices.into_iter().find(|device| device.key == key))
    }

    pub async fn set_direct_group_interface(
        &self,
        interface: Option<String>,
    ) -> Result<(), Stopped> {
        self.events
            .send(HubEvent::Command(Command::SetDirectGroupInterface(
                interface,
            )))
            .await
            .map_err(|_| Stopped)
    }

    pub async fn start_pairing(&self) -> Result<Result<String, PairingUnavailable>, Stopped> {
        self.ask(Command::StartPairing).await
    }

    pub async fn answer_pairing(&self, accept: bool) -> Result<bool, Stopped> {
        self.ask(|reply| Command::AnswerPairing { accept, reply })
            .await
    }

    pub async fn cancel_pairing(&self) -> Result<(), Stopped> {
        self.ask(Command::CancelPairing).await
    }

    pub async fn pairing_closes_at(&self) -> Result<Option<SystemTime>, Stopped> {
        self.ask(Command::PairingClosesAt).await
    }

    pub async fn join(&self, code: PairingCode) -> Result<Result<DeviceView, JoinFailed>, Stopped> {
        self.join_described(code, Vec::new()).await
    }

    pub async fn join_described(
        &self,
        code: PairingCode,
        description: Vec<u8>,
    ) -> Result<Result<DeviceView, JoinFailed>, Stopped> {
        self.ask(|reply| Command::Join {
            code,
            description,
            reply,
        })
        .await
    }

    pub async fn forget(&self, key: PublicKey) -> Result<bool, Stopped> {
        self.ask(|reply| Command::Forget { key, reply }).await
    }

    pub async fn send(&self, key: PublicKey, message: Vec<u8>) -> Result<bool, Stopped> {
        self.ask(|reply| Command::Send {
            key,
            message,
            reply,
        })
        .await
    }

    pub async fn lane(&self, key: PublicKey) -> Result<Option<Lane>, Stopped> {
        self.ask(|reply| Command::Lane {
            key,
            kind: LaneKind::Bulk,
            reply,
        })
        .await
    }

    pub async fn live_lane(&self, key: PublicKey) -> Result<Option<Lane>, Stopped> {
        self.ask(|reply| Command::Lane {
            key,
            kind: LaneKind::Live,
            reply,
        })
        .await
    }

    pub async fn accept_cable(
        &self,
        carrier: Carrier,
    ) -> Result<Result<PublicKey, LinkFailed>, Stopped> {
        let (reply, answer) = oneshot::channel();
        let event = match accept_cable_initiation(carrier, reply).await {
            Ok(event) => event,
            Err(error) => return Ok(Err(error.into())),
        };
        self.events.send(event).await.map_err(|_| Stopped)?;
        answer.await.map_err(|_| Stopped)
    }

    pub async fn open_cable(
        &self,
        carrier: Carrier,
        peer: PublicKey,
    ) -> Result<Result<PublicKey, LinkFailed>, Stopped> {
        self.open_carried(carrier, peer, Route::Cable).await
    }

    pub async fn accept_bluetooth(&self, carrier: Carrier) -> Result<io::Result<()>, Stopped> {
        let event = match read_bluetooth_opening(carrier).await {
            Ok(event) => event,
            Err(error) => return Ok(Err(error)),
        };
        self.events.send(event).await.map_err(|_| Stopped)?;
        Ok(Ok(()))
    }

    pub async fn open_bluetooth(
        &self,
        carrier: Carrier,
        peer: PublicKey,
    ) -> Result<Result<PublicKey, LinkFailed>, Stopped> {
        self.open_carried(carrier, peer, Route::Bluetooth).await
    }

    async fn open_carried(
        &self,
        carrier: Carrier,
        peer: PublicKey,
        route: Route,
    ) -> Result<Result<PublicKey, LinkFailed>, Stopped> {
        self.ask(|reply| Command::OpenCarried {
            peer,
            carrier,
            route,
            reply,
        })
        .await
    }

    pub async fn offer_join_carrier(&self, carrier: Carrier) -> Result<bool, Stopped> {
        self.ask(|reply| Command::OfferJoinCarrier { carrier, reply })
            .await
    }

    pub async fn join_reaching(&self) -> Result<bool, Stopped> {
        self.ask(Command::JoinReaching).await
    }

    pub async fn networks_changed(&self) -> Result<(), Stopped> {
        self.networks_changed_in(None).await
    }

    pub async fn networks_changed_in(&self, place: Option<String>) -> Result<(), Stopped> {
        self.events
            .send(HubEvent::NetworksChanged { place })
            .await
            .map_err(|_| Stopped)
    }

    pub async fn look_now(&self) -> Result<(), Stopped> {
        self.events
            .send(HubEvent::LookNow)
            .await
            .map_err(|_| Stopped)
    }

    async fn ask<T>(
        &self,
        command: impl FnOnce(oneshot::Sender<T>) -> Command,
    ) -> Result<T, Stopped> {
        let (reply, answer) = oneshot::channel();
        self.events
            .send(HubEvent::Command(command(reply)))
            .await
            .map_err(|_| Stopped)?;
        answer.await.map_err(|_| Stopped)
    }
}
