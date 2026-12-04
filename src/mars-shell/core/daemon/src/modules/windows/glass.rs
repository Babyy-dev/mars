use std::ops::RangeInclusive;

use serde_json::{Map, Value, json};

use crate::mailbox::CmdError;
use crate::modules::theme::choice::Choice;
use crate::modules::theme::settings_file::{
    Entry, GLASS, GLASS_BEND, GLASS_BLUR, GLASS_DARKEN, GLASS_FOCUSED, GLASS_OTHERS, GLASS_RIM,
    SOLID_APPS, WindowsSetting,
};

pub(super) const CUSTOM: &str = "custom";
const FOCUSED_RANGE: RangeInclusive<i64> = 50..=100;
const OTHERS_RANGE: RangeInclusive<i64> = 40..=100;
pub(super) const BLUR_RANGE: RangeInclusive<i64> = 0..=100;
pub(super) const DARKEN_RANGE: RangeInclusive<i64> = 0..=60;
pub(super) const BEND_RANGE: RangeInclusive<i64> = 0..=100;
pub(super) const MOST_GROUND: i64 = 100;
const FROSTED_GROUND: i64 = 85;
const GROUND_TENTHS_PER_OPACITY: i64 = 36;
const TENTHS: i64 = 10;
const LEAST_GROUND_WITH_BEND: i64 = 10;
const LEAST_GROUND_BLUR_ONLY: i64 = 45;
pub(super) const FULL_EDGE: i64 = 100;
pub(super) const MAX_SOLID_APPS: usize = 32;
const DEFAULT_SOLID_APPS: &str = "mpv imv vlc org.kde.kdenlive com.obsproject.Studio steam";

pub(super) const GLASSES: Choice = Choice {
    key: GLASS,
    names: &["solid", "frosted", "clear", CUSTOM],
    default: "frosted",
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Look {
    pub focused: i64,
    pub others: i64,
    pub blur: i64,
    pub darken: i64,
    pub bend: i64,
    pub rim: bool,
}

const SOLID: Look = Look {
    focused: 100,
    others: 100,
    blur: 0,
    darken: 0,
    bend: 0,
    rim: false,
};
const FROSTED: Look = Look {
    focused: 93,
    others: 84,
    blur: 90,
    darken: 0,
    bend: 0,
    rim: false,
};
const CLEAR: Look = Look {
    focused: 68,
    others: 58,
    blur: 18,
    darken: 50,
    bend: 100,
    rim: true,
};

const PRESETS: [(&str, Look); 3] = [("solid", SOLID), ("frosted", FROSTED), ("clear", CLEAR)];

fn preset(name: &str) -> Option<Look> {
    PRESETS
        .iter()
        .find(|(preset_name, _)| *preset_name == name)
        .map(|(_, look)| *look)
}

fn presets(bend_installed: bool) -> Value {
    let numbers: Map<String, Value> = PRESETS
        .iter()
        .map(|(name, look)| ((*name).to_string(), look.shown(bend_installed)))
        .collect();
    Value::Object(numbers)
}

#[must_use]
pub(super) fn least_ground(bend_installed: bool) -> i64 {
    if bend_installed {
        LEAST_GROUND_WITH_BEND
    } else {
        LEAST_GROUND_BLUR_ONLY
    }
}

#[must_use]
pub(super) fn ground(opacity: i64, bend_installed: bool) -> i64 {
    let tenths = FROSTED_GROUND * TENTHS + (opacity - FROSTED.focused) * GROUND_TENTHS_PER_OPACITY;
    (tenths + TENTHS / 2)
        .div_euclid(TENTHS)
        .clamp(least_ground(bend_installed), MOST_GROUND)
}

#[must_use]
pub(super) fn panel_edge(panel_ground: i64) -> i64 {
    let clear_window_shows = MOST_GROUND - CLEAR.focused;
    let panel_shows = (MOST_GROUND - panel_ground).max(clear_window_shows);
    (FULL_EDGE * clear_window_shows + panel_shows / 2).div_euclid(panel_shows)
}

impl Look {
    pub(super) fn in_effect(saved: &WindowsSetting) -> Look {
        let number = |value: Option<i64>, fallback: i64, range: RangeInclusive<i64>| {
            value
                .unwrap_or(fallback)
                .clamp(*range.start(), *range.end())
        };
        Look {
            focused: number(saved.glass_focused, FROSTED.focused, FOCUSED_RANGE),
            others: number(saved.glass_others, FROSTED.others, OTHERS_RANGE),
            blur: number(saved.glass_blur, FROSTED.blur, BLUR_RANGE),
            darken: number(saved.glass_darken, FROSTED.darken, DARKEN_RANGE),
            bend: number(saved.glass_bend, FROSTED.bend, BEND_RANGE),
            rim: saved.glass_rim.unwrap_or(FROSTED.rim),
        }
    }

    pub(super) fn after(saved: &WindowsSetting, entries: &[(&str, Entry)]) -> Look {
        let mut look = Look::in_effect(saved);
        for (key, entry) in entries {
            match (*key, entry) {
                (GLASS_FOCUSED, Entry::Integer(number)) => look.focused = *number,
                (GLASS_OTHERS, Entry::Integer(number)) => look.others = *number,
                (GLASS_BLUR, Entry::Integer(number)) => look.blur = *number,
                (GLASS_DARKEN, Entry::Integer(number)) => look.darken = *number,
                (GLASS_BEND, Entry::Integer(number)) => look.bend = *number,
                (GLASS_RIM, Entry::Flag(on)) => look.rim = *on,
                _ => {}
            }
        }
        look
    }

    pub(super) fn published(self, saved: &WindowsSetting, bend_installed: bool) -> Value {
        let mut glass = self.shown(bend_installed);
        glass["choice"] = json!(GLASSES.in_effect(saved.glass.as_deref()));
        glass["bend_installed"] = json!(bend_installed);
        glass["presets"] = presets(bend_installed);
        glass
    }

    fn shown(self, bend_installed: bool) -> Value {
        json!({
            "focused": self.focused,
            "others": self.others,
            "ground": ground(self.focused, bend_installed),
            "others_ground": ground(self.others, bend_installed),
            "blur": self.blur,
            "darken": self.darken,
            "bend": self.bend,
            "rim": self.rim,
        })
    }

    fn entries(self) -> [(&'static str, Entry); 6] {
        [
            (GLASS_FOCUSED, Entry::Integer(self.focused)),
            (GLASS_OTHERS, Entry::Integer(self.others)),
            (GLASS_BLUR, Entry::Integer(self.blur)),
            (GLASS_DARKEN, Entry::Integer(self.darken)),
            (GLASS_BEND, Entry::Integer(self.bend)),
            (GLASS_RIM, Entry::Flag(self.rim)),
        ]
    }
}

pub(super) fn solid_apps_in_effect(saved: &WindowsSetting) -> Vec<String> {
    saved
        .solid_apps
        .as_deref()
        .unwrap_or(DEFAULT_SOLID_APPS)
        .split_whitespace()
        .map(String::from)
        .collect()
}

pub(super) fn entries(
    args: &Value,
    saved: &WindowsSetting,
) -> Result<Vec<(&'static str, Entry)>, CmdError> {
    let mut entries = Vec::new();
    let asked = args
        .get(GLASS)
        .map(|name| GLASSES.entry(name))
        .transpose()?;
    let named_preset = match &asked {
        Some(Entry::Text(name)) => preset(name),
        _ => None,
    };
    let mut look = named_preset.unwrap_or_else(|| Look::in_effect(saved));
    let mut changed_by_number = false;
    for (key, range, slot) in [
        (GLASS_FOCUSED, FOCUSED_RANGE, &mut look.focused),
        (GLASS_OTHERS, OTHERS_RANGE, &mut look.others),
        (GLASS_BLUR, BLUR_RANGE, &mut look.blur),
        (GLASS_DARKEN, DARKEN_RANGE, &mut look.darken),
        (GLASS_BEND, BEND_RANGE, &mut look.bend),
    ] {
        if let Some(value) = args.get(key) {
            *slot = ranged(key, value, range)?;
            changed_by_number = true;
        }
    }
    if let Some(value) = args.get(GLASS_RIM) {
        look.rim = value
            .as_bool()
            .ok_or_else(|| CmdError::bad_request(format!("{GLASS_RIM}: true or false")))?;
        changed_by_number = true;
    }
    if changed_by_number {
        entries.push((GLASS, Entry::Text(CUSTOM.into())));
        entries.extend(look.entries());
    } else if let Some(choice) = asked {
        entries.push((GLASS, choice));
        if named_preset.is_some() {
            entries.extend(look.entries());
        }
    }
    if let Some(apps) = args.get(SOLID_APPS) {
        entries.push((SOLID_APPS, Entry::Text(solid_apps_text(apps)?)));
    }
    Ok(entries)
}

pub(super) fn ranged(
    key: &str,
    value: &Value,
    range: RangeInclusive<i64>,
) -> Result<i64, CmdError> {
    value
        .as_i64()
        .filter(|number| range.contains(number))
        .ok_or_else(|| {
            CmdError::bad_request(format!(
                "{key}: a whole number from {} to {}",
                range.start(),
                range.end()
            ))
        })
}

pub(super) fn is_window_class(class: &str) -> bool {
    !class.is_empty()
        && class
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || matches!(letter, '.' | '_' | '-'))
}

fn solid_apps_text(asked: &Value) -> Result<String, CmdError> {
    let wrong = || {
        CmdError::bad_request(format!(
            "{SOLID_APPS}: a list of window classes (letters, digits, dot, dash, underscore)"
        ))
    };
    let mut classes: Vec<&str> = Vec::new();
    for class in asked.as_array().ok_or_else(wrong)? {
        let class = class.as_str().ok_or_else(wrong)?;
        if !is_window_class(class) {
            return Err(wrong());
        }
        if !classes.contains(&class) {
            classes.push(class);
        }
    }
    if classes.len() > MAX_SOLID_APPS {
        return Err(CmdError::bad_request(format!(
            "{SOLID_APPS}: at most {MAX_SOLID_APPS} classes"
        )));
    }
    Ok(classes.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved_with(look: Look, choice: &str) -> WindowsSetting {
        WindowsSetting {
            glass: Some(choice.into()),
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
    fn nothing_in_the_file_reads_as_frosted_as_the_lua_reads_it() {
        let saved = WindowsSetting::default();
        assert_eq!(Look::in_effect(&saved), FROSTED);
        assert_eq!(GLASSES.in_effect(saved.glass.as_deref()), "frosted");
        assert_eq!(GLASSES.in_effect(Some("frosty")), "frosted");
        assert_eq!(
            solid_apps_in_effect(&saved),
            [
                "mpv",
                "imv",
                "vlc",
                "org.kde.kdenlive",
                "com.obsproject.Studio",
                "steam"
            ]
        );
        let empty = WindowsSetting {
            solid_apps: Some(String::new()),
            ..WindowsSetting::default()
        };
        assert!(solid_apps_in_effect(&empty).is_empty());
    }

    #[test]
    fn the_published_presets_are_the_numbers_each_choice_writes() {
        let saved = WindowsSetting::default();
        let published = Look::in_effect(&saved).published(&saved, false);
        let presets = published["presets"].as_object().unwrap();
        let mut names: Vec<&str> = presets.keys().map(String::as_str).collect();
        names.sort_unstable();
        assert_eq!(names, ["clear", "frosted", "solid"]);
        for (name, numbers) in presets {
            let written = entries(&json!({"glass": name}), &saved).unwrap();
            for (key, field) in [
                (GLASS_FOCUSED, "focused"),
                (GLASS_OTHERS, "others"),
                (GLASS_BLUR, "blur"),
                (GLASS_DARKEN, "darken"),
                (GLASS_BEND, "bend"),
            ] {
                let number = numbers[field].as_i64().unwrap();
                assert!(
                    written.contains(&(key, Entry::Integer(number))),
                    "{name} {field}"
                );
            }
            let rim = numbers["rim"].as_bool().unwrap();
            assert!(
                written.contains(&(GLASS_RIM, Entry::Flag(rim))),
                "{name} rim"
            );
        }
        assert_eq!(presets["frosted"]["focused"], 93);
        assert_eq!(published["choice"], "frosted");
        assert_eq!(published["focused"], 93);
        assert_eq!(published["bend_installed"], json!(false));
    }

    #[test]
    fn the_shells_ground_follows_the_opacity_down_to_a_floor_set_by_the_plugin() {
        assert_eq!(ground(FROSTED.focused, true), 85);
        assert_eq!(ground(FROSTED.focused, false), 85);
        assert_eq!(ground(100, true), 100);
        assert_eq!(ground(CLEAR.focused, true), 10);
        assert_eq!(ground(CLEAR.focused, false), 45);
        let published =
            Look::in_effect(&WindowsSetting::default()).published(&WindowsSetting::default(), true);
        assert_eq!(published["ground"], 85);
        assert_eq!(published["presets"]["clear"]["others_ground"], 10);
    }

    #[test]
    fn a_panel_shows_as_much_edge_as_a_clear_window_shows_through_its_face() {
        assert_eq!(panel_edge(CLEAR.focused), 100);
        assert_eq!(panel_edge(85), 100);
        assert_eq!(panel_edge(MOST_GROUND), 100);
        assert_eq!(panel_edge(LEAST_GROUND_WITH_BEND), 36);
        assert_eq!(panel_edge(36), 50);
    }

    #[test]
    fn the_look_after_a_change_is_the_saved_look_with_the_written_numbers() {
        let saved = saved_with(CLEAR, "clear");
        let written = entries(&json!({"glass": "solid"}), &saved).unwrap();
        assert_eq!(Look::after(&saved, &written), SOLID);
        let written = entries(&json!({"glass_rim": false}), &saved).unwrap();
        assert_eq!(
            Look::after(&saved, &written),
            Look {
                rim: false,
                ..CLEAR
            }
        );
        assert_eq!(Look::after(&saved, &[]), CLEAR);
    }

    #[test]
    fn a_number_outside_its_range_in_the_file_reads_at_the_nearest_end() {
        let saved = WindowsSetting {
            glass_focused: Some(10),
            glass_darken: Some(99),
            ..WindowsSetting::default()
        };
        let look = Look::in_effect(&saved);
        assert_eq!((look.focused, look.darken), (50, 60));
    }

    #[test]
    fn a_preset_writes_its_choice_and_its_numbers() {
        let asked = entries(&json!({"glass": "clear"}), &WindowsSetting::default()).unwrap();
        let mut expected = vec![(GLASS, Entry::Text("clear".into()))];
        expected.extend(CLEAR.entries());
        assert_eq!(asked, expected);
    }

    #[test]
    fn custom_alone_writes_only_the_choice() {
        let saved = saved_with(CLEAR, "clear");
        let asked = entries(&json!({"glass": "custom"}), &saved).unwrap();
        assert_eq!(asked, [(GLASS, Entry::Text("custom".into()))]);
    }

    #[test]
    fn a_number_or_the_rim_writes_itself_and_makes_the_glass_custom() {
        let saved = saved_with(CLEAR, "clear");
        let asked = entries(&json!({"glass_focused": 80}), &saved).unwrap();
        let mut expected = vec![(GLASS, Entry::Text("custom".into()))];
        expected.extend(
            Look {
                focused: 80,
                ..CLEAR
            }
            .entries(),
        );
        assert_eq!(asked, expected);
        let asked = entries(&json!({"glass_rim": false}), &saved).unwrap();
        assert!(asked.contains(&(GLASS_RIM, Entry::Flag(false))));
        assert_eq!(asked[0], (GLASS, Entry::Text("custom".into())));
    }

    #[test]
    fn a_number_beside_a_preset_changes_that_preset() {
        let asked = entries(
            &json!({"glass": "solid", "glass_blur": 40}),
            &saved_with(CLEAR, "clear"),
        )
        .unwrap();
        assert!(asked.contains(&(GLASS_BLUR, Entry::Integer(40))));
        assert!(asked.contains(&(GLASS_FOCUSED, Entry::Integer(SOLID.focused))));
        assert_eq!(asked[0], (GLASS, Entry::Text("custom".into())));
    }

    #[test]
    fn a_wrong_choice_number_or_rim_is_a_bad_request() {
        let saved = WindowsSetting::default();
        for wrong in [
            json!({"glass": "milky"}),
            json!({"glass": 1}),
            json!({"glass_focused": 49}),
            json!({"glass_focused": 101}),
            json!({"glass_others": 39}),
            json!({"glass_blur": -1}),
            json!({"glass_darken": 61}),
            json!({"glass_bend": 101}),
            json!({"glass_bend": 5.5}),
            json!({"glass_blur": "40"}),
            json!({"glass_rim": 1}),
        ] {
            assert_eq!(
                entries(&wrong, &saved).unwrap_err().code,
                "bad_request",
                "{wrong}"
            );
        }
    }

    #[test]
    fn solid_apps_are_deduped_and_stored_space_separated() {
        let asked = entries(
            &json!({"solid_apps": ["mpv", "org.kde.kdenlive", "mpv", "a-b_c"]}),
            &WindowsSetting::default(),
        )
        .unwrap();
        assert_eq!(
            asked,
            [(SOLID_APPS, Entry::Text("mpv org.kde.kdenlive a-b_c".into()))]
        );
        let none = entries(&json!({"solid_apps": []}), &WindowsSetting::default()).unwrap();
        assert_eq!(none, [(SOLID_APPS, Entry::Text(String::new()))]);
    }

    #[test]
    fn solid_apps_with_bad_classes_or_too_many_are_a_bad_request() {
        let many: Vec<String> = (0..=MAX_SOLID_APPS)
            .map(|index| format!("app{index}"))
            .collect();
        for wrong in [
            json!({"solid_apps": "mpv"}),
            json!({"solid_apps": [""]}),
            json!({"solid_apps": ["two words"]}),
            json!({"solid_apps": ["a\"b"]}),
            json!({"solid_apps": ["a|b"]}),
            json!({"solid_apps": [3]}),
            json!({"solid_apps": many}),
        ] {
            assert_eq!(
                entries(&wrong, &WindowsSetting::default())
                    .unwrap_err()
                    .code,
                "bad_request",
                "{wrong}"
            );
        }
    }
}
