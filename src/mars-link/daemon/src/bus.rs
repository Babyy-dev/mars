use tokio::sync::mpsc;
use tokio::sync::oneshot;
use zbus::fdo;
use zbus::interface;
use zbus::object_server::SignalEmitter;

use crate::hub::Command;
use crate::hub::DeviceView;
use crate::hub::HubEvent;

pub(crate) const BUS_NAME: &str = "org.mars.Link";
pub(crate) const OBJECT_PATH: &str = "/org/mars/Link";

pub(crate) struct LinkService {
    pub(crate) events: mpsc::Sender<HubEvent>,
}

impl LinkService {
    async fn ask<T>(&self, command: impl FnOnce(oneshot::Sender<T>) -> Command) -> fdo::Result<T> {
        let (reply, answer) = oneshot::channel();
        self.events
            .send(HubEvent::Command(command(reply)))
            .await
            .map_err(|_| fdo::Error::Failed("mars-link is stopping".to_owned()))?;
        answer
            .await
            .map_err(|_| fdo::Error::Failed("mars-link is stopping".to_owned()))
    }
}

#[interface(name = "org.mars.Link1")]
impl LinkService {
    async fn devices(&self) -> fdo::Result<Vec<DeviceView>> {
        self.ask(Command::Devices).await
    }

    async fn start_pairing(&self) -> fdo::Result<String> {
        self.ask(Command::StartPairing)
            .await?
            .map_err(|reason| fdo::Error::Failed(reason.to_string()))
    }

    async fn answer_pairing(&self, accept: bool) -> fdo::Result<bool> {
        self.ask(|reply| Command::AnswerPairing { accept, reply })
            .await
    }

    async fn cancel_pairing(&self) -> fdo::Result<()> {
        self.ask(Command::CancelPairing).await
    }

    async fn forget(&self, device: &str) -> fdo::Result<bool> {
        let key = device
            .parse()
            .map_err(|_| fdo::Error::InvalidArgs(format!("not a device key: {device}")))?;
        self.ask(|reply| Command::Forget { key, reply }).await
    }

    async fn ping(&self, device: &str) -> fdo::Result<bool> {
        let key = device
            .parse()
            .map_err(|_| fdo::Error::InvalidArgs(format!("not a device key: {device}")))?;
        self.ask(|reply| Command::Ping { key, reply }).await
    }

    #[zbus(signal)]
    pub(crate) async fn devices_changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    pub(crate) async fn pairing_request(
        emitter: &SignalEmitter<'_>,
        name: &str,
        device: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    pub(crate) async fn pairing_ended(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    pub(crate) async fn pinged(emitter: &SignalEmitter<'_>, device: &str) -> zbus::Result<()>;
}
