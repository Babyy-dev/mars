#![expect(
    clippy::used_underscore_binding,
    reason = "zbus's interface macro passes on the icon name the sheet doesn't show"
)]

use std::collections::HashMap;

use tokio::sync::{mpsc, oneshot};
use zbus::zvariant::OwnedValue;

pub(super) const AGENT_PATH: &str = "/com/marslinux/Shell/PolkitAgent";
const DISMISSED: &str = "The authentication was dismissed";
const UNIX_USER: &str = "unix-user";

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.PolicyKit1.Error")]
pub(super) enum AgentError {
    #[zbus(error)]
    ZBus(zbus::Error),
    Cancelled(String),
}

impl AgentError {
    pub(super) fn dismissed() -> AgentError {
        AgentError::Cancelled(DISMISSED.into())
    }
}

pub(super) type Verdict = oneshot::Sender<Result<(), AgentError>>;

pub(super) struct Begin {
    pub action_id: String,
    pub message: String,
    pub details: HashMap<String, String>,
    pub cookie: String,
    pub user_ids: Vec<u32>,
    pub verdict: Verdict,
}

pub(super) enum AgentCall {
    Begin(Begin),
    Cancel { cookie: String },
}

pub(super) struct Agent {
    pub calls: mpsc::UnboundedSender<AgentCall>,
}

fn user_id(kind: &str, details: &HashMap<String, OwnedValue>) -> Option<u32> {
    if kind != UNIX_USER {
        return None;
    }
    u32::try_from(details.get("uid")?).ok()
}

#[zbus::interface(name = "org.freedesktop.PolicyKit1.AuthenticationAgent")]
impl Agent {
    #[expect(
        clippy::too_many_arguments,
        reason = "polkitd's BeginAuthentication has six arguments"
    )]
    async fn begin_authentication(
        &self,
        action_id: String,
        message: String,
        _icon_name: String,
        details: HashMap<String, String>,
        cookie: String,
        identities: Vec<(String, HashMap<String, OwnedValue>)>,
    ) -> Result<(), AgentError> {
        let user_ids = identities
            .iter()
            .filter_map(|(kind, details)| user_id(kind, details))
            .collect();
        let (verdict, decided) = oneshot::channel();
        let begin = Begin {
            action_id,
            message,
            details,
            cookie,
            user_ids,
            verdict,
        };
        self.calls
            .send(AgentCall::Begin(begin))
            .map_err(|_| AgentError::dismissed())?;
        decided
            .await
            .unwrap_or_else(|_| Err(AgentError::dismissed()))
    }

    fn cancel_authentication(&self, cookie: String) {
        if self.calls.send(AgentCall::Cancel { cookie }).is_err() {
            log::debug!("polkit: polkitd took a request back while the module restarts");
        }
    }
}
