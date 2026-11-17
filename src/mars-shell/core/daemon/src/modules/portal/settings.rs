use std::collections::HashMap;

use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedValue, Value};

pub(super) const PATH: &str = "/org/freedesktop/portal/desktop";
const NAMESPACE: &str = "org.freedesktop.appearance";
const KEY: &str = "reduced-motion";
const VERSION: u32 = 1;
const ANY_UNDER: &str = ".*";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reduce {
    NoPreference,
    Reduce,
}

impl From<Reduce> for u32 {
    fn from(reduce: Reduce) -> u32 {
        match reduce {
            Reduce::NoPreference => 0,
            Reduce::Reduce => 1,
        }
    }
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.portal.Error")]
pub(super) enum PortalError {
    #[zbus(error)]
    ZBus(zbus::Error),
    NotFound(String),
}

fn wanted(namespace: &str, patterns: &[String]) -> bool {
    patterns.is_empty()
        || patterns.iter().any(|pattern| {
            namespace == *pattern
                || pattern
                    .strip_suffix(ANY_UNDER)
                    .is_some_and(|prefix| namespace.starts_with(&format!("{prefix}.")))
        })
}

fn no_preference() -> OwnedValue {
    OwnedValue::from(u32::from(Reduce::NoPreference))
}

pub(super) struct AppearanceSettings;

#[zbus::interface(name = "org.freedesktop.impl.portal.Settings")]
impl AppearanceSettings {
    #[expect(clippy::unused_self, reason = "a D-Bus method needs its object")]
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a D-Bus method's arguments arrive owned"
    )]
    fn read_all(&self, namespaces: Vec<String>) -> HashMap<String, HashMap<String, OwnedValue>> {
        let mut found = HashMap::new();
        if wanted(NAMESPACE, &namespaces) {
            found.insert(
                NAMESPACE.to_string(),
                HashMap::from([(KEY.to_string(), no_preference())]),
            );
        }
        found
    }

    #[expect(clippy::unused_self, reason = "a D-Bus method needs its object")]
    fn read(&self, namespace: &str, key: &str) -> Result<OwnedValue, PortalError> {
        if namespace == NAMESPACE && key == KEY {
            Ok(no_preference())
        } else {
            Err(PortalError::NotFound("Requested setting not found".into()))
        }
    }

    #[zbus(property(emits_changed_signal = "const"), name = "version")]
    #[expect(clippy::unused_self, reason = "a D-Bus property needs its object")]
    fn version(&self) -> u32 {
        VERSION
    }

    #[zbus(signal)]
    async fn setting_changed(
        emitter: &SignalEmitter<'_>,
        namespace: &str,
        key: &str,
        value: Value<'_>,
    ) -> zbus::Result<()>;
}

impl AppearanceSettings {
    pub(super) async fn reduced_motion_changed(
        emitter: &SignalEmitter<'_>,
        reduce: Reduce,
    ) -> zbus::Result<()> {
        AppearanceSettings::setting_changed(emitter, NAMESPACE, KEY, Value::from(u32::from(reduce)))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patterns(list: &[&str]) -> Vec<String> {
        list.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn read_all_patterns_are_names_or_a_prefix_ending_in_dot_star() {
        assert!(wanted(NAMESPACE, &[]));
        assert!(wanted(
            NAMESPACE,
            &patterns(&["org.freedesktop.appearance"])
        ));
        assert!(wanted(NAMESPACE, &patterns(&["org.freedesktop.*"])));
        assert!(!wanted(
            NAMESPACE,
            &patterns(&["org.gnome.*", "org.freedesktop.appearance.x", "*"])
        ));
    }
}
