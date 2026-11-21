use std::time::Duration;

use futures_util::StreamExt;
use serde::Serialize;
use tokio::time;
use zbus::match_rule::Builder as MatchRuleBuilder;
use zbus::message::Type as MessageType;
use zbus::names::{BusName, MemberName};
use zbus::proxy::MethodFlags;
use zbus::zvariant::{DynamicDeserialize, DynamicType};
use zbus::{Connection, MatchRule, Message, MessageStream};

use super::devices::Row;
use super::setup::SetupStatus;
use super::sound::{Row as SoundRow, Together};
use crate::modules::arrangement::device_screen::ScreenRow;
use crate::util::bus_call::CallError;
use crate::util::objmgr;

const NAME: &str = "org.mars.Link";
const PATH: &str = "/org/mars/Link";
const INTERFACE: &str = "org.mars.Link1";
const BUS: &str = "org.freedesktop.DBus";
const ANSWER_LIMIT: Duration = Duration::from_secs(5);
const PAIRING_LIMIT: Duration = Duration::from_secs(20);
const QUEUED_SIGNALS: usize = 64;

#[derive(Clone)]
pub(super) struct Service {
    proxy: zbus::Proxy<'static>,
}

impl Service {
    pub(super) async fn new(connection: &Connection) -> zbus::Result<Service> {
        let proxy = objmgr::plain(connection, NAME, PATH, INTERFACE).await?;
        Ok(Service { proxy })
    }

    async fn call<B, R>(&self, method: &str, body: &B, within: Duration) -> Result<R, CallError>
    where
        B: Serialize + DynamicType,
        R: for<'d> DynamicDeserialize<'d> + Default,
    {
        let flags = MethodFlags::NoAutoStart.into();
        let answer = self.proxy.call_with_flags::<_, B, R>(method, flags, body);
        let reply = time::timeout(within, answer)
            .await
            .map_err(|_| CallError::TimedOut(within))??;
        Ok(reply.unwrap_or_default())
    }

    pub(super) async fn devices(&self) -> Result<Vec<Row>, CallError> {
        self.call("Devices", &(), ANSWER_LIMIT).await
    }

    pub(super) async fn start_pairing(&self) -> Result<String, CallError> {
        self.call("StartPairing", &(), PAIRING_LIMIT).await
    }

    pub(super) async fn start_setup(&self) -> Result<String, CallError> {
        self.call("StartSetup", &(), PAIRING_LIMIT).await
    }

    pub(super) async fn stop_setup(&self) -> Result<(), CallError> {
        self.call("StopSetup", &(), ANSWER_LIMIT).await
    }

    pub(super) async fn setup(&self) -> Result<SetupStatus, CallError> {
        self.call("Setup", &(), ANSWER_LIMIT).await
    }

    pub(super) async fn answer_pairing(&self, accept: bool) -> Result<bool, CallError> {
        self.call("AnswerPairing", &(accept,), ANSWER_LIMIT).await
    }

    pub(super) async fn cancel_pairing(&self) -> Result<(), CallError> {
        self.call("CancelPairing", &(), ANSWER_LIMIT).await
    }

    pub(super) async fn pairing_closes_at(&self) -> u64 {
        self.call("PairingClosesAt", &(), ANSWER_LIMIT)
            .await
            .unwrap_or_default()
    }

    pub(super) async fn sound(&self) -> Result<Vec<SoundRow>, CallError> {
        self.call("Sound", &(), ANSWER_LIMIT).await
    }

    pub(super) async fn together(&self) -> Result<Together, CallError> {
        self.call("Together", &(), ANSWER_LIMIT).await
    }

    pub(super) async fn set_together(
        &self,
        sinks: &[String],
        description: &str,
    ) -> Result<(), CallError> {
        self.call("SetTogether", &(sinks, description), ANSWER_LIMIT)
            .await
    }

    pub(super) async fn forget(&self, id: &str) -> Result<bool, CallError> {
        self.call("Forget", &(id,), ANSWER_LIMIT).await
    }

    pub(super) async fn ping(&self, id: &str) -> Result<bool, CallError> {
        self.call("Ping", &(id,), ANSWER_LIMIT).await
    }
}

pub(super) async fn owner(connection: &Connection) -> Option<String> {
    let bus = zbus::fdo::DBusProxy::new(connection).await.ok()?;
    let owner = bus
        .get_name_owner(BusName::from_static_str(NAME).ok()?)
        .await;
    owner.ok().map(|owner| owner.to_string())
}

pub(super) enum Heard {
    Owner(Option<String>),
    Said { sender: String, said: Said },
}

pub(super) enum Said {
    DevicesChanged,
    SoundChanged,
    PairingRequest {
        name: String,
        model: String,
        screen: ScreenRow,
    },
    PairingEnded,
    PairingCodeChanged {
        code: String,
    },
    SetupChanged(SetupStatus),
    Other,
}

pub(super) struct Signals {
    owners: MessageStream,
    said: MessageStream,
}

impl Signals {
    pub(super) async fn listen(connection: &Connection) -> zbus::Result<Signals> {
        let owners = MatchRule::builder()
            .msg_type(MessageType::Signal)
            .sender(BUS)?
            .interface(BUS)?
            .member("NameOwnerChanged")?
            .arg(0, NAME)
            .map(MatchRuleBuilder::build)?;
        let said = MatchRule::builder()
            .msg_type(MessageType::Signal)
            .interface(INTERFACE)?
            .path(PATH)
            .map(MatchRuleBuilder::build)?;
        Ok(Signals {
            owners: MessageStream::for_match_rule(owners, connection, Some(QUEUED_SIGNALS)).await?,
            said: MessageStream::for_match_rule(said, connection, Some(QUEUED_SIGNALS)).await?,
        })
    }

    pub(super) async fn next(&mut self) -> Option<Heard> {
        loop {
            let heard = tokio::select! {
                Some(message) = self.owners.next() => message.ok().and_then(|m| owner_changed(&m)),
                Some(message) = self.said.next() => message.ok().map(|m| said(&m)),
                else => return None,
            };
            if let Some(heard) = heard {
                return Some(heard);
            }
        }
    }
}

fn owner_changed(message: &Message) -> Option<Heard> {
    let (_name, _old, new) = message
        .body()
        .deserialize::<(String, String, String)>()
        .ok()?;
    Some(Heard::Owner((!new.is_empty()).then_some(new)))
}

fn said(message: &Message) -> Heard {
    let header = message.header();
    let sender = header.sender().map(ToString::to_string).unwrap_or_default();
    let said = match header.member().map(MemberName::as_str).unwrap_or_default() {
        "DevicesChanged" => Said::DevicesChanged,
        "SoundChanged" => Said::SoundChanged,
        "PairingEnded" => Said::PairingEnded,
        "PairingRequest" => pairing_request(message),
        "PairingCodeChanged" => match message.body().deserialize::<String>() {
            Ok(code) => Said::PairingCodeChanged { code },
            Err(_) => Said::Other,
        },
        "SetupChanged" => match message.body().deserialize::<SetupStatus>() {
            Ok(status) => Said::SetupChanged(status),
            Err(_) => Said::Other,
        },
        _ => Said::Other,
    };
    Heard::Said { sender, said }
}

fn pairing_request(message: &Message) -> Said {
    let body = message.body();
    if let Ok((name, _key, model, screen)) =
        body.deserialize::<(String, String, String, ScreenRow)>()
    {
        return Said::PairingRequest {
            name,
            model,
            screen,
        };
    }
    match body.deserialize::<(String, String)>() {
        Ok((name, _key)) => Said::PairingRequest {
            name,
            model: String::new(),
            screen: ScreenRow::default(),
        },
        Err(_) => Said::Other,
    }
}
