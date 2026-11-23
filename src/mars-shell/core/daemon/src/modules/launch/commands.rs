use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::hub::Hub;
use crate::mailbox::CmdError;
use crate::util;

pub(crate) const MODULE: &str = "launch";
pub(super) const STARTED: &str = "launch.started";
pub(super) const EXITED: &str = "launch.exited";
pub(super) const WINDOW_OPENED: &str = "launch.window_opened";
pub(super) const CLAIMED: &str = "launch.claimed";
pub(super) const SLOT_RELEASED: &str = "launch.slot_released";
pub(super) const CANCELLED: &str = "launch.cancelled";

const OPEN_WINDOW_EVENT: &str = "openwindow>>";
const CLAIMED_EVENT: &str = "hyprskeleton>>claimed,";
const RESERVED_EVENT: &str = "hyprskeleton>>reserved,";
const RELEASED_EVENT: &str = "hyprskeleton>>released,";
const CANCELLED_EVENT: &str = "hyprskeleton>>cancelled,";
const OPEN_WINDOW_FIELDS: usize = 4;
const OPEN_WINDOW_CLASS_FIELD: usize = 2;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Started {
    pub token: String,
    pub desktop_id: String,
    pub pid: u32,
    pub unit: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Exited {
    pub token: String,
}

pub(crate) fn tell_started(
    hub: &Hub,
    desktop_id: String,
    pid: u32,
    unit: Option<String>,
    exited: impl Future<Output = ()> + Send + 'static,
) {
    let token = util::random_hex();
    let started = Started {
        token: token.clone(),
        desktop_id,
        pid,
        unit,
    };
    hub.tell(MODULE, STARTED, json!(started));
    let hub = hub.clone();
    tokio::spawn(async move {
        exited.await;
        hub.tell(MODULE, EXITED, json!(Exited { token }));
    });
}

#[derive(Serialize, Deserialize)]
pub(super) struct WindowOpened {
    pub class: String,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Claimed {
    pub token: String,
}

#[derive(Serialize, Deserialize)]
pub(super) struct SlotReleased {
    pub token: String,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Cancelled {
    pub token: String,
}

pub(super) fn arguments<T: for<'de> Deserialize<'de>>(args: Value) -> Result<T, CmdError> {
    serde_json::from_value(args).map_err(|error| CmdError::bad_request(error.to_string()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WindowEvent {
    Opened { class: String },
    Claimed { token: String },
    Reserved { token: String },
    Released { token: String },
    Cancelled { token: String },
}

impl WindowEvent {
    #[must_use]
    pub(crate) fn heard(line: &[u8]) -> Option<WindowEvent> {
        let line = str::from_utf8(line).ok()?.trim_end();
        if let Some(fields) = line.strip_prefix(OPEN_WINDOW_EVENT) {
            let fields: Vec<&str> = fields.splitn(OPEN_WINDOW_FIELDS, ',').collect();
            let class = fields.get(OPEN_WINDOW_CLASS_FIELD)?;
            return Some(WindowEvent::Opened {
                class: class.to_lowercase(),
            });
        }
        if let Some(fields) = line.strip_prefix(CLAIMED_EVENT) {
            let (token, _address) = fields.split_once(',')?;
            return Some(WindowEvent::Claimed {
                token: token.to_string(),
            });
        }
        if let Some(fields) = line.strip_prefix(RESERVED_EVENT) {
            let (token, _box) = fields.split_once(',')?;
            return Some(WindowEvent::Reserved {
                token: token.to_string(),
            });
        }
        if let Some(token) = line.strip_prefix(CANCELLED_EVENT) {
            return Some(WindowEvent::Cancelled {
                token: token.to_string(),
            });
        }
        let token = line.strip_prefix(RELEASED_EVENT)?;
        Some(WindowEvent::Released {
            token: token.to_string(),
        })
    }

    #[must_use]
    pub(crate) fn changes_slots(&self) -> bool {
        !matches!(
            self,
            WindowEvent::Opened { .. } | WindowEvent::Cancelled { .. }
        )
    }

    pub(crate) fn tell(&self, hub: &Hub) {
        let (verb, args) = match self {
            WindowEvent::Opened { class } => (WINDOW_OPENED, json!({"class": class})),
            WindowEvent::Claimed { token } => (CLAIMED, json!({"token": token})),
            WindowEvent::Released { token } => (SLOT_RELEASED, json!({"token": token})),
            WindowEvent::Cancelled { token } => (CANCELLED, json!({"token": token})),
            WindowEvent::Reserved { .. } => return,
        };
        hub.tell(MODULE, verb, args);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_opened_window_gives_its_class_lowercased() {
        assert_eq!(
            WindowEvent::heard(b"openwindow>>80a1b2,2,Zen,Mozilla, Zen\n"),
            Some(WindowEvent::Opened {
                class: "zen".into()
            })
        );
    }

    #[test]
    fn an_opened_window_without_all_fields_is_not_heard() {
        assert_eq!(WindowEvent::heard(b"openwindow>>80a1b2,2"), None);
    }

    #[test]
    fn a_claim_gives_the_token() {
        assert_eq!(
            WindowEvent::heard(b"hyprskeleton>>claimed,ab12,0x80a1b2\n"),
            Some(WindowEvent::Claimed {
                token: "ab12".into()
            })
        );
    }

    #[test]
    fn a_reservation_and_a_release_give_the_token() {
        assert_eq!(
            WindowEvent::heard(b"hyprskeleton>>reserved,ab12,965,20,935,1040\n"),
            Some(WindowEvent::Reserved {
                token: "ab12".into()
            })
        );
        assert_eq!(
            WindowEvent::heard(b"hyprskeleton>>released,ab12\n"),
            Some(WindowEvent::Released {
                token: "ab12".into()
            })
        );
    }

    #[test]
    fn a_cancel_gives_the_token_and_leaves_the_slots_to_its_release() {
        let cancelled = WindowEvent::heard(b"hyprskeleton>>cancelled,ab12\n").unwrap();
        assert_eq!(
            cancelled,
            WindowEvent::Cancelled {
                token: "ab12".into()
            }
        );
        assert!(!cancelled.changes_slots());
    }

    #[test]
    fn a_claim_without_an_address_and_other_events_are_not_heard() {
        assert_eq!(WindowEvent::heard(b"hyprskeleton>>claimed,ab12"), None);
        assert_eq!(WindowEvent::heard(b"hyprskeleton>>reserved,ab12"), None);
        assert_eq!(
            WindowEvent::heard(b"hyprskeleton>>moved,ab12,1,2,3,4"),
            None
        );
        assert_eq!(WindowEvent::heard(b"closewindow>>80a1b2"), None);
    }
}
