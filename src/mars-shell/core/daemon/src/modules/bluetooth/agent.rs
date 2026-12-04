#![expect(
    clippy::used_underscore_binding,
    reason = "zbus's interface macro passes on the arguments an agent method ignores"
)]

use tokio::sync::{mpsc, oneshot};
use zbus::Connection;
use zbus::message::Header;
use zbus::zvariant::OwnedObjectPath;

use super::view::BLUEZ;

pub(super) const AGENT_PATH: &str = "/com/marslinux/shell/bluetooth_agent";
const RESTARTING: &str = "restarting";
const NOT_BLUETOOTHD: &str = "not bluetoothd";

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.Error")]
pub(super) enum AgentError {
    #[zbus(error)]
    ZBus(zbus::Error),
    Rejected(String),
    Canceled(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Question {
    Authorize,
    PinShown,
    PasskeyShown { entered: u16 },
    Confirm,
    Pin,
    Passkey,
}

#[derive(Debug)]
pub(super) enum Answer {
    Done,
    Pin(String),
    Passkey(u32),
}

pub(super) type Answering = oneshot::Sender<Result<Answer, AgentError>>;

pub(super) struct Asked {
    pub device: String,
    pub question: Question,
    pub code: String,
    pub answer: Answering,
}

pub(super) enum AgentRequest {
    Ask(Asked),
    Cancel,
}

pub(super) struct Agent {
    pub requests: mpsc::UnboundedSender<AgentRequest>,
    pub conn: Connection,
}

impl Agent {
    async fn sent_by_bluetoothd(&self, header: &Header<'_>) -> bool {
        let Ok(dbus) = zbus::fdo::DBusProxy::new(&self.conn).await else {
            return false;
        };
        let Ok(name) = zbus::names::BusName::try_from(BLUEZ) else {
            return false;
        };
        let owner = dbus.get_name_owner(name).await.ok();
        let sender = header.sender().map(ToString::to_string);
        owner.is_some_and(|owner| Some(owner.to_string()) == sender)
    }

    async fn ask(
        &self,
        header: &Header<'_>,
        device: &OwnedObjectPath,
        question: Question,
        code: String,
    ) -> Result<Answer, AgentError> {
        if !self.sent_by_bluetoothd(header).await {
            return Err(AgentError::Rejected(NOT_BLUETOOTHD.into()));
        }
        let (answer, answered) = oneshot::channel();
        let asked = Asked {
            device: device.to_string(),
            question,
            code,
            answer,
        };
        self.requests
            .send(AgentRequest::Ask(asked))
            .map_err(|_| AgentError::Canceled(RESTARTING.into()))?;
        answered
            .await
            .unwrap_or_else(|_| Err(AgentError::Canceled(RESTARTING.into())))
    }
}

fn unexpected(answer: &Answer) -> AgentError {
    AgentError::Rejected(format!("{answer:?} doesn't answer this"))
}

#[zbus::interface(name = "org.bluez.Agent1")]
impl Agent {
    #[expect(
        clippy::unused_self,
        reason = "zbus serves an interface's methods through &self"
    )]
    fn release(&self) {}

    async fn request_pin_code(
        &self,
        #[zbus(header)] header: Header<'_>,
        device: OwnedObjectPath,
    ) -> Result<String, AgentError> {
        match self
            .ask(&header, &device, Question::Pin, String::new())
            .await?
        {
            Answer::Pin(pin) => Ok(pin),
            other => Err(unexpected(&other)),
        }
    }

    async fn display_pin_code(
        &self,
        #[zbus(header)] header: Header<'_>,
        device: OwnedObjectPath,
        pin: String,
    ) -> Result<(), AgentError> {
        self.ask(&header, &device, Question::PinShown, pin).await?;
        Ok(())
    }

    async fn request_passkey(
        &self,
        #[zbus(header)] header: Header<'_>,
        device: OwnedObjectPath,
    ) -> Result<u32, AgentError> {
        match self
            .ask(&header, &device, Question::Passkey, String::new())
            .await?
        {
            Answer::Passkey(passkey) => Ok(passkey),
            other => Err(unexpected(&other)),
        }
    }

    async fn display_passkey(
        &self,
        #[zbus(header)] header: Header<'_>,
        device: OwnedObjectPath,
        passkey: u32,
        entered: u16,
    ) -> Result<(), AgentError> {
        let question = Question::PasskeyShown { entered };
        self.ask(&header, &device, question, format!("{passkey:06}"))
            .await?;
        Ok(())
    }

    async fn request_confirmation(
        &self,
        #[zbus(header)] header: Header<'_>,
        device: OwnedObjectPath,
        passkey: u32,
    ) -> Result<(), AgentError> {
        self.ask(&header, &device, Question::Confirm, format!("{passkey:06}"))
            .await?;
        Ok(())
    }

    async fn request_authorization(
        &self,
        #[zbus(header)] header: Header<'_>,
        device: OwnedObjectPath,
    ) -> Result<(), AgentError> {
        self.ask(&header, &device, Question::Authorize, String::new())
            .await?;
        Ok(())
    }

    async fn authorize_service(
        &self,
        #[zbus(header)] header: Header<'_>,
        device: OwnedObjectPath,
        _uuid: String,
    ) -> Result<(), AgentError> {
        self.ask(&header, &device, Question::Authorize, String::new())
            .await?;
        Ok(())
    }

    fn cancel(&self) {
        if self.requests.send(AgentRequest::Cancel).is_err() {
            log::debug!("bluetooth: BlueZ took its question back while the module restarts");
        }
    }
}
