use tokio::time::Instant;
use zbus::MessageStream;

use super::prompter::Callback;
use super::properties::Properties;
use super::secret_calls::Learned;
use super::secret_exchange::SecretExchange;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Password,
    Confirm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    Readied,
    Asking(Kind),
    Answered,
    Refused,
}

pub(super) struct Active {
    pub callback: Callback,
    pub exchange: SecretExchange,
    pub properties: Properties,
    pub stage: Stage,
    pub row: Option<String>,
    pub failed: u32,
    pub learned: Learned,
    pub began: Instant,
    pub caller_gone: MessageStream,
}

impl Active {
    pub(super) fn learn(&mut self, learned: Learned) -> bool {
        let mut new = false;
        if self.learned.requester.is_none() && learned.requester.is_some() {
            self.learned.requester = learned.requester;
            new = true;
        }
        if self.learned.keyring.is_none() && learned.keyring.is_some() {
            self.learned.keyring = learned.keyring;
            new = true;
        }
        new
    }

    #[must_use]
    pub(super) fn asking(&self) -> Option<Kind> {
        match self.stage {
            Stage::Asking(kind) => Some(kind),
            Stage::Readied | Stage::Answered | Stage::Refused => None,
        }
    }
}
