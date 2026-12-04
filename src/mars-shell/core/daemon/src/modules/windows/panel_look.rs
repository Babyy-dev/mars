use std::ops::RangeInclusive;

use serde_json::{Map, Value, json};

use super::glass::{self, BEND_RANGE, CUSTOM, DARKEN_RANGE, Look, MOST_GROUND};
use crate::mailbox::CmdError;
use crate::modules::theme::choice::Choice;
use crate::modules::theme::settings_file::{
    Entry, PANEL_BEND, PANEL_DARKEN, PANEL_EDGE, PANEL_GLASS, PANEL_GROUND, PANEL_RIM,
    WindowsSetting,
};

const FOLLOW: &str = "follow";
const GROUND_RANGE: RangeInclusive<i64> = 10..=MOST_GROUND;

pub(super) const PANEL_GLASSES: Choice = Choice {
    key: PANEL_GLASS,
    names: &[FOLLOW, "solid", "frosted", "clear", CUSTOM],
    default: FOLLOW,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PanelLook {
    pub ground: i64,
    pub darken: i64,
    pub bend: i64,
    pub rim: bool,
}

const SOLID: PanelLook = PanelLook {
    ground: 100,
    darken: 0,
    bend: 0,
    rim: false,
};
const FROSTED: PanelLook = PanelLook {
    ground: 85,
    darken: 0,
    bend: 0,
    rim: false,
};
const CLEAR: PanelLook = PanelLook {
    ground: 10,
    darken: 50,
    bend: 100,
    rim: true,
};

const PRESETS: [(&str, PanelLook); 3] = [("solid", SOLID), ("frosted", FROSTED), ("clear", CLEAR)];

fn preset(name: &str) -> Option<PanelLook> {
    PRESETS
        .iter()
        .find(|(preset_name, _)| *preset_name == name)
        .map(|(_, look)| *look)
}

fn presets(bend_installed: bool) -> Value {
    let numbers: Map<String, Value> = PRESETS
        .iter()
        .map(|(name, look)| ((*name).to_string(), look.floored(bend_installed).numbers()))
        .collect();
    Value::Object(numbers)
}

fn choice_in_effect(saved: &WindowsSetting) -> &str {
    PANEL_GLASSES.in_effect(saved.panel_glass.as_deref())
}

impl PanelLook {
    fn following(windows: Look, bend_installed: bool) -> PanelLook {
        PanelLook {
            ground: glass::ground(windows.focused, bend_installed),
            darken: windows.darken,
            bend: windows.bend,
            rim: windows.rim,
        }
    }

    fn named(name: &str, windows: Look, bend_installed: bool) -> Option<PanelLook> {
        if name == FOLLOW {
            return Some(PanelLook::following(windows, bend_installed));
        }
        preset(name)
    }

    fn saved(saved: &WindowsSetting) -> PanelLook {
        let number = |value: Option<i64>, fallback: i64, range: RangeInclusive<i64>| {
            value
                .unwrap_or(fallback)
                .clamp(*range.start(), *range.end())
        };
        PanelLook {
            ground: number(saved.panel_ground, FROSTED.ground, GROUND_RANGE),
            darken: number(saved.panel_darken, FROSTED.darken, DARKEN_RANGE),
            bend: number(saved.panel_bend, FROSTED.bend, BEND_RANGE),
            rim: saved.panel_rim.unwrap_or(FROSTED.rim),
        }
    }

    pub(super) fn in_effect(saved: &WindowsSetting, bend_installed: bool) -> PanelLook {
        let look = if choice_in_effect(saved) == FOLLOW {
            PanelLook::following(Look::in_effect(saved), bend_installed)
        } else {
            PanelLook::saved(saved)
        };
        look.floored(bend_installed)
    }

    fn floored(self, bend_installed: bool) -> PanelLook {
        PanelLook {
            ground: self.ground.max(glass::least_ground(bend_installed)),
            ..self
        }
    }

    pub(super) fn published(self, saved: &WindowsSetting, bend_installed: bool) -> Value {
        let mut shown = self.numbers();
        shown["choice"] = json!(choice_in_effect(saved));
        shown["least_ground"] = json!(glass::least_ground(bend_installed));
        shown["presets"] = presets(bend_installed);
        shown
    }

    fn numbers(self) -> Value {
        json!({
            "ground": self.ground,
            "darken": self.darken,
            "bend": self.bend,
            "rim": self.rim,
        })
    }

    fn entries(self) -> [(&'static str, Entry); 5] {
        [
            (PANEL_GROUND, Entry::Integer(self.ground)),
            edge_entry(glass::panel_edge(self.ground)),
            (PANEL_DARKEN, Entry::Integer(self.darken)),
            (PANEL_BEND, Entry::Integer(self.bend)),
            (PANEL_RIM, Entry::Flag(self.rim)),
        ]
    }
}

pub(super) fn edge_out_of_step(saved: &WindowsSetting, bend_installed: bool) -> Option<i64> {
    let edge = glass::panel_edge(PanelLook::in_effect(saved, bend_installed).ground);
    (saved.panel_edge.unwrap_or(glass::FULL_EDGE) != edge).then_some(edge)
}

pub(super) fn edge_entry(edge: i64) -> (&'static str, Entry) {
    (PANEL_EDGE, Entry::Integer(edge))
}

pub(super) struct WindowsGlass {
    pub look: Look,
    pub bend_installed: bool,
}

pub(super) fn entries(
    args: &Value,
    saved: &WindowsSetting,
    windows: &WindowsGlass,
) -> Result<Vec<(&'static str, Entry)>, CmdError> {
    let asked = args
        .get(PANEL_GLASS)
        .map(|name| PANEL_GLASSES.entry(name))
        .transpose()?;
    let asked_name = match &asked {
        Some(Entry::Text(name)) => Some(name.as_str()),
        _ => None,
    };
    let choice = asked_name.unwrap_or_else(|| choice_in_effect(saved));
    let follows = choice == FOLLOW;
    let mut look = PanelLook::named(choice, windows.look, windows.bend_installed)
        .unwrap_or_else(|| PanelLook::in_effect(saved, windows.bend_installed));
    let changed_by_number = numbers_asked(args, &mut look)?;
    let mut entries = Vec::new();
    if changed_by_number {
        entries.push((PANEL_GLASS, Entry::Text(CUSTOM.into())));
        entries.extend(look.entries());
    } else if let Some(asked_choice) = asked {
        entries.push((PANEL_GLASS, asked_choice));
        entries.extend(look.entries());
    } else if follows && look != PanelLook::saved(saved) {
        entries.extend(look.entries());
    }
    Ok(entries)
}

fn numbers_asked(args: &Value, look: &mut PanelLook) -> Result<bool, CmdError> {
    let mut changed = false;
    for (key, range, slot) in [
        (PANEL_GROUND, GROUND_RANGE, &mut look.ground),
        (PANEL_DARKEN, DARKEN_RANGE, &mut look.darken),
        (PANEL_BEND, BEND_RANGE, &mut look.bend),
    ] {
        if let Some(value) = args.get(key) {
            *slot = glass::ranged(key, value, range)?;
            changed = true;
        }
    }
    if let Some(value) = args.get(PANEL_RIM) {
        look.rim = value
            .as_bool()
            .ok_or_else(|| CmdError::bad_request(format!("{PANEL_RIM}: true or false")))?;
        changed = true;
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn windows(look: Look, bend_installed: bool) -> WindowsGlass {
        WindowsGlass {
            look,
            bend_installed,
        }
    }

    fn clear_windows() -> Look {
        Look {
            focused: 68,
            others: 58,
            blur: 18,
            darken: 50,
            bend: 100,
            rim: true,
        }
    }

    fn saved_following(look: Look) -> WindowsSetting {
        WindowsSetting {
            glass_focused: Some(look.focused),
            glass_others: Some(look.others),
            glass_blur: Some(look.blur),
            glass_darken: Some(look.darken),
            glass_bend: Some(look.bend),
            glass_rim: Some(look.rim),
            ..WindowsSetting::default()
        }
    }

    #[test]
    fn nothing_in_the_file_follows_frosted_windows_as_the_lua_reads_it() {
        let saved = WindowsSetting::default();
        assert_eq!(choice_in_effect(&saved), FOLLOW);
        assert_eq!(PanelLook::in_effect(&saved, true), FROSTED);
        assert_eq!(PanelLook::in_effect(&saved, false), FROSTED);
        assert_eq!(PanelLook::saved(&saved), FROSTED);
    }

    #[test]
    fn following_takes_the_windows_numbers_and_a_ground_from_the_focused_opacity() {
        let saved = saved_following(clear_windows());
        let with_bend = PanelLook::in_effect(&saved, true);
        assert_eq!(
            with_bend,
            PanelLook {
                ground: 10,
                darken: 50,
                bend: 100,
                rim: true
            }
        );
        assert_eq!(PanelLook::in_effect(&saved, false).ground, 45);
        let solid = WindowsSetting {
            glass_focused: Some(100),
            ..WindowsSetting::default()
        };
        assert_eq!(PanelLook::in_effect(&solid, true).ground, 100);
        let a_little_clearer = WindowsSetting {
            glass_focused: Some(90),
            ..WindowsSetting::default()
        };
        assert_eq!(PanelLook::in_effect(&a_little_clearer, true).ground, 74);
    }

    #[test]
    fn a_ground_under_the_floor_reads_at_the_floor_without_the_plugin() {
        let saved = WindowsSetting {
            panel_glass: Some("clear".into()),
            panel_ground: Some(10),
            ..WindowsSetting::default()
        };
        assert_eq!(PanelLook::in_effect(&saved, true).ground, 10);
        assert_eq!(PanelLook::in_effect(&saved, false).ground, 45);
    }

    #[test]
    fn a_windows_change_while_following_writes_the_panel_numbers() {
        let saved = WindowsSetting::default();
        let asked = entries(
            &json!({"glass": "clear"}),
            &saved,
            &windows(clear_windows(), true),
        )
        .unwrap();
        assert_eq!(asked, PanelLook::following(clear_windows(), true).entries());
        let unchanged = entries(&json!({}), &saved, &windows(Look::in_effect(&saved), true));
        assert_eq!(unchanged.unwrap(), []);
    }

    #[test]
    fn a_windows_change_leaves_a_panel_look_of_its_own_alone() {
        let saved = WindowsSetting {
            panel_glass: Some("solid".into()),
            ..WindowsSetting::default()
        };
        let asked = entries(
            &json!({"glass_focused": 70, "glass_rim": true}),
            &saved,
            &windows(clear_windows(), true),
        )
        .unwrap();
        assert_eq!(asked, []);
    }

    #[test]
    fn follow_or_a_preset_writes_its_choice_and_its_numbers() {
        let saved = WindowsSetting::default();
        let asked = entries(
            &json!({"panel_glass": "clear"}),
            &saved,
            &windows(Look::in_effect(&saved), false),
        )
        .unwrap();
        let mut expected = vec![(PANEL_GLASS, Entry::Text("clear".into()))];
        expected.extend(CLEAR.entries());
        assert_eq!(asked, expected);
        assert!(asked.contains(&(PANEL_EDGE, Entry::Integer(36))));
        let asked = entries(
            &json!({"panel_glass": "follow"}),
            &saved,
            &windows(clear_windows(), false),
        )
        .unwrap();
        let mut expected = vec![(PANEL_GLASS, Entry::Text(FOLLOW.into()))];
        expected.extend(PanelLook::following(clear_windows(), false).entries());
        assert_eq!(asked, expected);
    }

    #[test]
    fn custom_keeps_the_numbers_in_effect() {
        let saved = saved_following(clear_windows());
        let asked = entries(
            &json!({"panel_glass": "custom"}),
            &saved,
            &windows(clear_windows(), true),
        )
        .unwrap();
        let mut expected = vec![(PANEL_GLASS, Entry::Text(CUSTOM.into()))];
        expected.extend(PanelLook::following(clear_windows(), true).entries());
        assert_eq!(asked, expected);
    }

    #[test]
    fn a_number_or_the_rim_writes_itself_and_makes_the_panel_glass_custom() {
        let saved = WindowsSetting::default();
        let asked = entries(
            &json!({"panel_ground": 60}),
            &saved,
            &windows(Look::in_effect(&saved), true),
        )
        .unwrap();
        let mut expected = vec![(PANEL_GLASS, Entry::Text(CUSTOM.into()))];
        expected.extend(
            PanelLook {
                ground: 60,
                ..FROSTED
            }
            .entries(),
        );
        assert_eq!(asked, expected);
        let asked = entries(
            &json!({"panel_glass": "solid", "panel_rim": true}),
            &saved,
            &windows(Look::in_effect(&saved), true),
        )
        .unwrap();
        assert_eq!(asked[0], (PANEL_GLASS, Entry::Text(CUSTOM.into())));
        assert!(asked.contains(&(PANEL_RIM, Entry::Flag(true))));
        assert!(asked.contains(&(PANEL_EDGE, Entry::Integer(100))));
        assert!(asked.contains(&(PANEL_GROUND, Entry::Integer(SOLID.ground))));
    }

    #[test]
    fn the_published_presets_are_the_numbers_each_choice_writes() {
        let saved = WindowsSetting::default();
        let published = PanelLook::in_effect(&saved, true).published(&saved, true);
        let presets = published["presets"].as_object().unwrap();
        for (name, numbers) in presets {
            let written = entries(
                &json!({"panel_glass": name}),
                &saved,
                &windows(Look::in_effect(&saved), true),
            )
            .unwrap();
            for (key, field) in [
                (PANEL_GROUND, "ground"),
                (PANEL_DARKEN, "darken"),
                (PANEL_BEND, "bend"),
            ] {
                let number = numbers[field].as_i64().unwrap();
                assert!(
                    written.contains(&(key, Entry::Integer(number))),
                    "{name} {field}"
                );
            }
        }
        assert_eq!(published["choice"], FOLLOW);
        assert_eq!(published["ground"], 85);
        assert_eq!(published["least_ground"], 10);
    }

    #[test]
    fn a_saved_edge_missing_or_out_of_step_with_the_ground_in_effect_is_caught_up() {
        let mut saved = WindowsSetting::default();
        assert_eq!(edge_out_of_step(&saved, true), None);
        saved.panel_glass = Some(CUSTOM.into());
        saved.panel_ground = Some(10);
        assert_eq!(edge_out_of_step(&saved, true), Some(36));
        saved.panel_edge = Some(36);
        assert_eq!(edge_out_of_step(&saved, true), None);
        let floor_without_lens = glass::panel_edge(glass::least_ground(false));
        assert_eq!(edge_out_of_step(&saved, false), Some(floor_without_lens));
        saved.panel_edge = None;
        assert_eq!(edge_out_of_step(&saved, true), Some(36));
    }

    #[test]
    fn a_wrong_panel_choice_number_or_rim_is_a_bad_request() {
        let saved = WindowsSetting::default();
        for wrong in [
            json!({"panel_glass": "milky"}),
            json!({"panel_ground": 9}),
            json!({"panel_ground": 101}),
            json!({"panel_darken": 61}),
            json!({"panel_bend": 101}),
            json!({"panel_bend": 5.5}),
            json!({"panel_rim": "on"}),
        ] {
            assert_eq!(
                entries(&wrong, &saved, &windows(Look::in_effect(&saved), true))
                    .unwrap_err()
                    .code,
                "bad_request",
                "{wrong}"
            );
        }
    }
}
