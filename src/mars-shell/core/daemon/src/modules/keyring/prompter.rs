#![expect(
    clippy::needless_pass_by_value,
    reason = "zbus hands an interface method its arguments owned"
)]

use std::collections::HashMap;

use tokio::sync::{mpsc, oneshot};
use zbus::message::Header;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

pub(super) const PROMPTER_PATH: &str = "/org/gnome/keyring/Prompter";
pub(super) const CALLBACK_INTERFACE: &str = "org.gnome.keyring.internal.Prompter.Callback";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Callback {
    pub caller: String,
    pub path: OwnedObjectPath,
}

pub(super) struct Perform {
    pub callback: Callback,
    pub kind: String,
    pub properties: HashMap<String, OwnedValue>,
    pub exchange: String,
    pub accepted: oneshot::Sender<Result<(), String>>,
}

pub(super) enum PrompterCall {
    Begin(Callback),
    Perform(Perform),
    Stop(Callback),
}

pub(super) struct Prompter {
    pub calls: mpsc::UnboundedSender<PrompterCall>,
}

fn callback_of(header: &Header<'_>, path: OwnedObjectPath) -> zbus::fdo::Result<Callback> {
    let caller = header
        .sender()
        .ok_or_else(|| zbus::fdo::Error::Failed("a call with no sender".into()))?;
    Ok(Callback {
        caller: caller.to_string(),
        path,
    })
}

impl Prompter {
    fn pass_on(&self, call: PrompterCall) -> zbus::fdo::Result<()> {
        self.calls
            .send(call)
            .map_err(|_| zbus::fdo::Error::Failed("the prompter is stopping".into()))
    }
}

#[zbus::interface(name = "org.gnome.keyring.internal.Prompter")]
impl Prompter {
    fn begin_prompting(
        &self,
        #[zbus(header)] header: Header<'_>,
        callback: OwnedObjectPath,
    ) -> zbus::fdo::Result<()> {
        self.pass_on(PrompterCall::Begin(callback_of(&header, callback)?))
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "gcr's PerformPrompt has four arguments, beside the header zbus passes"
    )]
    async fn perform_prompt(
        &self,
        #[zbus(header)] header: Header<'_>,
        callback: OwnedObjectPath,
        kind: String,
        properties: HashMap<String, OwnedValue>,
        exchange: String,
    ) -> zbus::fdo::Result<()> {
        let (accepted, decided) = oneshot::channel();
        self.pass_on(PrompterCall::Perform(Perform {
            callback: callback_of(&header, callback)?,
            kind,
            properties,
            exchange,
            accepted,
        }))?;
        decided
            .await
            .map_err(|_| zbus::fdo::Error::Failed("the prompter is stopping".into()))?
            .map_err(zbus::fdo::Error::InvalidArgs)
    }

    fn stop_prompting(
        &self,
        #[zbus(header)] header: Header<'_>,
        callback: OwnedObjectPath,
    ) -> zbus::fdo::Result<()> {
        self.pass_on(PrompterCall::Stop(callback_of(&header, callback)?))
    }
}
