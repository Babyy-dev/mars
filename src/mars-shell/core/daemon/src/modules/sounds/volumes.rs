use serde_json::{Value, json};

use super::events::Group;
use crate::modules::theme::settings_file::{NOTIFICATIONS_VOLUME, SYSTEM_VOLUME, SoundsSetting};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Volumes {
    notifications: f64,
    system: f64,
}

impl Volumes {
    #[must_use]
    pub(super) fn from_setting(setting: &SoundsSetting) -> Volumes {
        Volumes {
            notifications: setting.notifications_volume,
            system: setting.system_volume,
        }
    }

    #[must_use]
    pub(super) fn of(self, group: Group) -> f64 {
        match group {
            Group::Notifications => self.notifications,
            Group::System => self.system,
        }
    }

    pub(super) fn set(&mut self, group: Group, level: f64) {
        match group {
            Group::Notifications => self.notifications = level,
            Group::System => self.system = level,
        }
    }

    #[must_use]
    pub(super) fn as_json(self) -> Value {
        json!({
            Group::Notifications.as_str(): self.notifications,
            Group::System.as_str(): self.system,
        })
    }
}

#[must_use]
pub(super) fn settings_key(group: Group) -> &'static str {
    match group {
        Group::Notifications => NOTIFICATIONS_VOLUME,
        Group::System => SYSTEM_VOLUME,
    }
}
