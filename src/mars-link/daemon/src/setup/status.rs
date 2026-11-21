use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use zbus::zvariant::SerializeDict;
use zbus::zvariant::Type;

use super::network::SetupNetwork;

const OFF: &str = "off";
const STARTING: &str = "starting";
const ON: &str = "on";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Closed {
    Paired,
    TimeUp,
    Stopped,
    Failed,
}

impl Closed {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Paired => "paired",
            Self::TimeUp => "timeout",
            Self::Stopped => "stopped",
            Self::Failed => "failed",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, SerializeDict, Type)]
#[zvariant(
    signature = "a{sv}",
    rename_all = "camelCase",
    crate = "zbus::zvariant"
)]
pub(crate) struct SetupStatus {
    state: String,
    closed: String,
    detail: String,
    ssid: String,
    password: String,
    wifi_qr: String,
    pub(super) phones: u32,
    sent: u64,
    total: u64,
    downloads: u32,
    closes_at: u64,
}

impl Default for SetupStatus {
    fn default() -> Self {
        Self {
            state: OFF.to_owned(),
            closed: String::new(),
            detail: String::new(),
            ssid: String::new(),
            password: String::new(),
            wifi_qr: String::new(),
            phones: 0,
            sent: 0,
            total: 0,
            downloads: 0,
            closes_at: 0,
        }
    }
}

impl SetupStatus {
    pub(super) fn starting(network: &SetupNetwork, app_bytes: u64, closes_at: SystemTime) -> Self {
        Self {
            state: STARTING.to_owned(),
            ssid: network.name.clone(),
            password: network.passphrase.clone(),
            wifi_qr: network.wifi_qr(),
            total: app_bytes,
            closes_at: closes_at
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since| since.as_secs()),
            ..Self::default()
        }
    }

    pub(super) fn off(closed: Closed, detail: String) -> Self {
        Self {
            closed: closed.as_str().to_owned(),
            detail,
            ..Self::default()
        }
    }

    pub(super) fn is_on(&self) -> bool {
        self.state == ON
    }

    pub(super) fn network_changed(&mut self, on: bool, detail: &str, phones: u32) -> bool {
        let state = if on { ON } else { STARTING };
        let detail = if on { "" } else { detail };
        let changed = self.state != state || self.detail != detail || self.phones != phones;
        state.clone_into(&mut self.state);
        detail.clone_into(&mut self.detail);
        self.phones = phones;
        changed
    }

    pub(super) fn app_sent(&mut self, bytes: u64, total: u64) -> bool {
        self.sent = bytes;
        self.total = total;
        let finished = bytes == total;
        if finished {
            self.downloads += 1;
        }
        finished
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_new_run_carries_the_network_and_starts_empty() {
        let network = SetupNetwork {
            name: "mars-link setup 1ac32".to_owned(),
            passphrase: "abcdefghjkmn".to_owned(),
        };
        let at = UNIX_EPOCH + Duration::from_hours(500_000);
        let mut status = SetupStatus::starting(&network, 1000, at);
        assert_eq!(status.state, STARTING);
        assert_eq!(status.ssid, network.name);
        assert_eq!(status.wifi_qr, network.wifi_qr());
        assert_eq!((status.total, status.closes_at), (1000, 1_800_000_000));

        assert!(status.network_changed(false, "Waiting for Wi-Fi to connect", 0));
        assert!(!status.network_changed(false, "Waiting for Wi-Fi to connect", 0));
        assert!(status.network_changed(true, "", 1));
        assert!(status.is_on());

        assert!(!status.app_sent(0, 1000));
        assert!(status.app_sent(1000, 1000));
        assert_eq!(status.downloads, 1);
    }

    #[test]
    fn closing_keeps_only_why() {
        let status = SetupStatus::off(Closed::TimeUp, String::new());
        assert_eq!(
            status,
            SetupStatus {
                closed: "timeout".to_owned(),
                ..SetupStatus::default()
            }
        );
    }
}
