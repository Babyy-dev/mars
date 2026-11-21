use std::time::Duration;

use crate::speaker::Transport;

pub const NETWORK_TARGET: Duration = Duration::from_millis(50);
pub const CABLE_TARGET: Duration = Duration::from_millis(30);
pub const RELEASE_AFTER: Duration = Duration::from_secs(2);

#[must_use]
pub fn target(transport: Transport) -> Duration {
    match transport {
        Transport::Network => NETWORK_TARGET,
        Transport::Cable => CABLE_TARGET,
    }
}
