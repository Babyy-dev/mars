use std::io;

use thiserror::Error;
use tokio::task::JoinError;

use super::model::NO_HELPER;

const NO_ACCESS: &str = "No permission: run setup.sh, which installs mars-vpn's polkit rule.";

#[derive(Debug, Error)]
pub(super) enum VpnError {
    #[error("{NO_ACCESS}")]
    NoAccess,
    #[error("{0}")]
    Refused(String),
    #[error("No server called {0}")]
    NoServer(String),
    #[error("Nothing to connect to in {0}")]
    NothingIn(String),
    #[error("No servers yet: mars-vpn import FILE")]
    NoServers,
    #[error("Not on Wi-Fi; name the network")]
    NotOnWifi,
    #[error("{NO_HELPER}")]
    NoHelper,
    #[error("Cancelled")]
    Cancelled,
    #[error("wgcf, which signs up for Cloudflare WARP, isn't installed: run setup.sh")]
    NoWgcf,
    #[error("Cloudflare didn't sign this computer up: {0}")]
    WarpRefused(String),
    #[error("{0}")]
    Io(#[from] io::Error),
}

impl From<JoinError> for VpnError {
    fn from(stopped: JoinError) -> VpnError {
        VpnError::Io(io::Error::other(stopped))
    }
}
