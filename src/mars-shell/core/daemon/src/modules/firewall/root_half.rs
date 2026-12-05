use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::mailbox::CmdError;
use crate::util::root_socket::{self, RootFailure};
use crate::util::system_root;

const SOCKET: &str = "run/mars/firewall.sock";
const STATUS: &str = "status";
const DENIED: &str = "denied";
const FAILED: &str = "failed";
const NOT_INSTALLED: &str = "ufw is not installed";
const NOT_SET_UP: &str = "Firewall control isn't set up yet: run setup.sh.";
const UNANSWERED: &str = "The firewall's helper didn't answer.";
const UFW_MISSING: &str = "The firewall (ufw) isn't installed yet: run setup.sh.";
const SOCKET_POLL_LIMIT_INTERVAL_SEC: Duration = Duration::from_secs(10);
const SERVICE_TIMEOUT_START_SEC: Duration = Duration::from_mins(6);
const PAST_THE_HELPER: Duration = Duration::from_secs(10);
const READ_WITHIN: Duration = SOCKET_POLL_LIMIT_INTERVAL_SEC.saturating_add(PAST_THE_HELPER);
const PASSWORD_ASK_WITHIN: Duration = SERVICE_TIMEOUT_START_SEC.saturating_add(PAST_THE_HELPER);

pub(super) struct Watched {
    pub(super) dir: &'static str,
    pub(super) only_file: Option<&'static str>,
}

pub(super) const WATCH: [Watched; 2] = [
    Watched {
        dir: "etc/ufw",
        only_file: None,
    },
    Watched {
        dir: "etc/default",
        only_file: Some("ufw"),
    },
];

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub(super) struct Allowance {
    id: String,
    name: Option<String>,
    about: String,
    ports: Vec<String>,
    from: Vec<String>,
    place: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub(super) struct FirewallState {
    pub(super) on: bool,
    pub(super) blocked: bool,
    pub(super) allowed: Vec<Allowance>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Switch {
    On,
    Blocked,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Change {
    On,
    Off,
    Block,
    Unblock,
}

impl Change {
    #[must_use]
    pub(super) fn of(switch: Switch, value: bool) -> Change {
        match (switch, value) {
            (Switch::On, true) => Change::On,
            (Switch::On, false) => Change::Off,
            (Switch::Blocked, true) => Change::Block,
            (Switch::Blocked, false) => Change::Unblock,
        }
    }

    #[must_use]
    pub(super) fn switch(self) -> Switch {
        match self {
            Change::On | Change::Off => Switch::On,
            Change::Block | Change::Unblock => Switch::Blocked,
        }
    }

    fn request(self) -> &'static str {
        match self {
            Change::On => "on",
            Change::Off => "off",
            Change::Block => "block",
            Change::Unblock => "unblock",
        }
    }
}

pub(super) struct RootHalf {
    root: PathBuf,
}

impl RootHalf {
    #[must_use]
    pub(super) fn of_system() -> RootHalf {
        RootHalf {
            root: system_root(),
        }
    }

    #[must_use]
    pub(super) fn path(&self, under_root: &str) -> PathBuf {
        self.root.join(under_root)
    }

    pub(super) fn state(&self) -> Result<FirewallState, CmdError> {
        let told = root_socket::told(&self.root.join(SOCKET), STATUS, READ_WITHIN)
            .map_err(|failure| refusal(&failure))?;
        serde_json::from_str(&told).map_err(|error| {
            CmdError::new(FAILED, format!("the firewall's state didn't read: {error}"))
        })
    }

    pub(super) fn change(&self, steps: &[Change]) -> Result<(), CmdError> {
        for step in steps {
            root_socket::asked(&self.root.join(SOCKET), step.request(), PASSWORD_ASK_WITHIN)
                .map_err(|failure| refusal(&failure))?;
        }
        Ok(())
    }
}

fn refusal(failure: &RootFailure) -> CmdError {
    if failure.is_not_set_up() {
        return CmdError::unavailable(NOT_SET_UP.into());
    }
    match failure {
        RootFailure::Refused(reason) if reason == NOT_INSTALLED => {
            CmdError::unavailable(UFW_MISSING.into())
        }
        RootFailure::Refused(reason) if reason == DENIED => {
            CmdError::denied("The firewall wasn't changed: not allowed.".into())
        }
        RootFailure::Unanswered => CmdError::new(FAILED, UNANSWERED.into()),
        RootFailure::Io(_) | RootFailure::Refused(_) => CmdError::new(FAILED, failure.to_string()),
    }
}
