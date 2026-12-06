use std::collections::BTreeMap;

use serde_json::Value;

use super::monitor::{Monitor, focused_or_first};
use crate::modules::launch::{Placement, WindowEvent};
use crate::util::py;

#[derive(Default)]
pub(super) struct Slots {
    workspace_of: BTreeMap<String, i64>,
}

impl Slots {
    pub(super) fn apply(&mut self, events: &[WindowEvent], monitors: &Value) {
        for event in events {
            match event {
                WindowEvent::Reserved {
                    token,
                    placement: Placement::Tiled,
                } => {
                    if let Some(workspace) = focused_workspace(monitors) {
                        self.workspace_of.insert(token.clone(), workspace);
                    }
                }
                WindowEvent::Claimed { token } | WindowEvent::Released { token } => {
                    self.workspace_of.remove(token);
                }
                WindowEvent::Reserved {
                    placement: Placement::Floating,
                    ..
                }
                | WindowEvent::Opened { .. }
                | WindowEvent::Cancelled { .. } => {}
            }
        }
    }

    #[must_use]
    pub(super) fn without_slots(&self, mut workspaces: Value) -> Value {
        for workspace in workspaces.as_array_mut().into_iter().flatten() {
            let id = py::int_of(workspace.get("id"));
            let slots = self.workspace_of.values().filter(|&&on| on == id).count();
            let slots = i64::try_from(slots).unwrap_or(i64::MAX);
            let windows = py::int_of(workspace.get("windows"));
            workspace["windows"] = (windows - slots).max(0).into();
        }
        workspaces
    }
}

fn focused_workspace(monitors: &Value) -> Option<i64> {
    let monitors = Monitor::all(monitors);
    focused_or_first(&monitors)?.active_workspace
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::modules::bar::Numbering;

    fn reserved(token: &str) -> WindowEvent {
        WindowEvent::Reserved {
            token: token.into(),
            placement: Placement::Tiled,
        }
    }

    fn monitors() -> Value {
        json!([
            {"name": "A", "focused": false, "activeWorkspace": {"id": 1}},
            {"name": "B", "focused": true, "activeWorkspace": {"id": 3}},
        ])
    }

    fn windows_of(workspaces: &Value) -> Vec<i64> {
        workspaces
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["windows"].as_i64().unwrap())
            .collect()
    }

    fn workspaces() -> Value {
        json!([
            {"id": 1, "windows": 1},
            {"id": 3, "windows": 2},
        ])
    }

    #[test]
    fn a_reservation_is_not_a_window_on_the_focused_monitors_workspace() {
        let mut slots = Slots::default();
        slots.apply(&[reserved("a")], &monitors());
        assert_eq!(windows_of(&slots.without_slots(workspaces())), [1, 1]);
        slots.apply(&[reserved("b")], &monitors());
        assert_eq!(windows_of(&slots.without_slots(workspaces())), [1, 0]);
    }

    #[test]
    fn a_floating_card_takes_no_slot() {
        let mut slots = Slots::default();
        let floating = WindowEvent::Reserved {
            token: "f".into(),
            placement: Placement::Floating,
        };
        slots.apply(&[floating], &monitors());
        assert_eq!(windows_of(&slots.without_slots(workspaces())), [1, 2]);
        slots.apply(&[WindowEvent::Released { token: "f".into() }], &monitors());
        assert_eq!(windows_of(&slots.without_slots(workspaces())), [1, 2]);
    }

    #[test]
    fn a_claim_or_a_release_counts_the_workspace_again() {
        let mut slots = Slots::default();
        slots.apply(&[reserved("a"), reserved("b")], &monitors());
        slots.apply(
            &[
                WindowEvent::Claimed { token: "a".into() },
                WindowEvent::Released { token: "b".into() },
            ],
            &monitors(),
        );
        assert_eq!(windows_of(&slots.without_slots(workspaces())), [1, 2]);
    }

    #[test]
    fn a_window_that_beat_its_card_leaves_every_count_alone() {
        let mut slots = Slots::default();
        slots.apply(&[reserved("a")], &monitors());
        slots.apply(
            &[
                WindowEvent::Claimed { token: "b".into() },
                WindowEvent::Released { token: "b".into() },
            ],
            &monitors(),
        );
        assert_eq!(windows_of(&slots.without_slots(workspaces())), [1, 1]);
    }

    #[test]
    fn the_count_never_goes_below_zero_and_the_bar_sees_it_empty() {
        let mut slots = Slots::default();
        slots.apply(&[reserved("a")], &monitors());
        let counted =
            slots.without_slots(json!([{"id": 3, "name": "3", "monitor": "B", "windows": 1}]));
        let monitors = json!([{"name": "B", "activeWorkspace": {"id": 3}}]);
        let bar = super::super::rows::bar("B", &counted, &monitors, Numbering::default()).unwrap();
        assert_eq!(bar.iter().find(|w| w["num"] == 3).unwrap()["empty"], true);
    }
}
