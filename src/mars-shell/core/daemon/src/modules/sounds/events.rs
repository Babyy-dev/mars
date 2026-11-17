use std::fmt;
use std::str::FromStr;

use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ByDefault {
    FromTheTheme,
    Silent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Group {
    Notifications,
    System,
}

impl Group {
    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Group::Notifications => "notifications",
            Group::System => "system",
        }
    }
}

#[derive(Debug, Error)]
#[error("group: \"notifications\" or \"system\"")]
pub(super) struct UnknownGroup;

impl FromStr for Group {
    type Err = UnknownGroup;

    fn from_str(word: &str) -> Result<Group, UnknownGroup> {
        match word {
            "notifications" => Ok(Group::Notifications),
            "system" => Ok(Group::System),
            _ => Err(UnknownGroup),
        }
    }
}

struct EventRow {
    id: &'static str,
    group: Group,
    by_default: ByDefault,
}

const fn row(id: &'static str, group: Group, by_default: ByDefault) -> EventRow {
    EventRow {
        id,
        group,
        by_default,
    }
}

const EVENTS: [EventRow; 17] = [
    row("message", Group::Notifications, ByDefault::FromTheTheme),
    row(
        "message-new-instant",
        Group::Notifications,
        ByDefault::FromTheTheme,
    ),
    row(
        "dialog-warning",
        Group::Notifications,
        ByDefault::FromTheTheme,
    ),
    row(
        "phone-incoming-call",
        Group::Notifications,
        ByDefault::FromTheTheme,
    ),
    row(
        "alarm-clock-elapsed",
        Group::Notifications,
        ByDefault::FromTheTheme,
    ),
    row(
        "audio-volume-change",
        Group::System,
        ByDefault::FromTheTheme,
    ),
    row("screen-capture", Group::System, ByDefault::FromTheTheme),
    row("power-plug", Group::System, ByDefault::FromTheTheme),
    row("power-unplug", Group::System, ByDefault::FromTheTheme),
    row("battery-low", Group::System, ByDefault::FromTheTheme),
    row("device-added", Group::System, ByDefault::FromTheTheme),
    row("device-removed", Group::System, ByDefault::FromTheTheme),
    row("complete", Group::System, ByDefault::FromTheTheme),
    row("bell", Group::System, ByDefault::FromTheTheme),
    row("desktop-login", Group::System, ByDefault::Silent),
    row("x-mars-key", Group::System, ByDefault::Silent),
    row("x-mars-click", Group::System, ByDefault::Silent),
];

const STAND_INS: [(&str, &str); 1] = [("battery-low", "dialog-warning")];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct EventId(usize);

pub(super) const LOGIN: &str = "desktop-login";
pub(super) const KEY_PRESS: &str = "x-mars-key";
pub(super) const POINTER_CLICK: &str = "x-mars-click";
pub(super) const DEVICE_ADDED: &str = "device-added";
pub(super) const DEVICE_REMOVED: &str = "device-removed";

impl EventId {
    #[must_use]
    pub(super) fn known(id: &str) -> Option<EventId> {
        EVENTS.iter().position(|event| event.id == id).map(EventId)
    }

    #[must_use]
    pub(super) fn named(id: &'static str) -> EventId {
        EventId::known(id).expect("the names the module plays itself are in the event table")
    }

    pub(super) fn all() -> impl Iterator<Item = EventId> {
        (0..EVENTS.len()).map(EventId)
    }

    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        EVENTS[self.0].id
    }

    #[must_use]
    pub(super) fn group(self) -> Group {
        EVENTS[self.0].group
    }

    #[must_use]
    pub(super) fn by_default(self) -> ByDefault {
        EVENTS[self.0].by_default
    }

    #[must_use]
    pub(super) fn stand_in(self) -> Option<EventId> {
        STAND_INS
            .iter()
            .find(|(event, _)| *event == self.as_str())
            .and_then(|(_, stand_in)| EventId::known(stand_in))
    }
}

impl fmt::Display for EventId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[must_use]
pub(in crate::modules) fn is_event(id: &str) -> bool {
    EventId::known(id).is_some()
}
