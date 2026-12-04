#![expect(
    clippy::used_underscore_binding,
    reason = "zbus's interface macro passes on the arguments an agent method ignores"
)]

use tokio::sync::{mpsc, oneshot};
use zbus::zvariant::OwnedObjectPath;

pub(super) const AGENT_PATH: &str = "/com/marslinux/shell/wifi_agent";
const NO_ENTERPRISE: &str = "enterprise networks aren't supported here";
const RESTARTING: &str = "restarting";

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "net.connman.iwd.Agent.Error")]
pub(super) enum AgentError {
    #[zbus(error)]
    ZBus(zbus::Error),
    Canceled(String),
}

pub(super) type Passphrase = oneshot::Sender<Result<String, AgentError>>;

pub(super) enum AgentRequest {
    Passphrase { network: String, answer: Passphrase },
    Cancel,
}

pub(super) struct Agent {
    pub requests: mpsc::UnboundedSender<AgentRequest>,
}

impl Agent {
    fn send(&self, request: AgentRequest) -> Result<(), AgentError> {
        self.requests
            .send(request)
            .map_err(|_| AgentError::Canceled(RESTARTING.into()))
    }
}

#[zbus::interface(name = "net.connman.iwd.Agent")]
impl Agent {
    #[expect(
        clippy::unused_self,
        reason = "zbus serves an interface's methods through &self"
    )]
    fn release(&self) {}

    async fn request_passphrase(&self, network: OwnedObjectPath) -> Result<String, AgentError> {
        let (answer, answered) = oneshot::channel();
        self.send(AgentRequest::Passphrase {
            network: network.to_string(),
            answer,
        })?;
        answered
            .await
            .unwrap_or_else(|_| Err(AgentError::Canceled(RESTARTING.into())))
    }

    #[expect(
        clippy::unused_self,
        reason = "zbus serves an interface's methods through &self"
    )]
    fn request_private_key_passphrase(
        &self,
        _network: OwnedObjectPath,
    ) -> Result<String, AgentError> {
        Err(AgentError::Canceled(NO_ENTERPRISE.into()))
    }

    #[expect(
        clippy::unused_self,
        reason = "zbus serves an interface's methods through &self"
    )]
    fn request_user_name_and_password(
        &self,
        _network: OwnedObjectPath,
    ) -> Result<(String, String), AgentError> {
        Err(AgentError::Canceled(NO_ENTERPRISE.into()))
    }

    #[expect(
        clippy::unused_self,
        reason = "zbus serves an interface's methods through &self"
    )]
    fn request_user_password(
        &self,
        _network: OwnedObjectPath,
        _user: String,
    ) -> Result<String, AgentError> {
        Err(AgentError::Canceled(NO_ENTERPRISE.into()))
    }

    fn cancel(&self, _reason: String) {
        if self.send(AgentRequest::Cancel).is_err() {
            log::debug!("wifi: iwd took its question back while the module restarts");
        }
    }
}
