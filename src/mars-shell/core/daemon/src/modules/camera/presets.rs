use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::knob::{DEFAULT_FPS, Knob};
use super::picture::{FPS_KEY, Picture};
use crate::modules::theme::settings_file::CameraSetting;

pub(super) const NATURAL: &str = "Natural";
const LOW_LIGHT_FPS: i64 = 15;
const WARM: i64 = 50;
const EXTRA_WARM: i64 = 100;
const COOL: i64 = -100;
const SHADOWS_LIFTED: i64 = 100;
const GRAIN_AVERAGED: i64 = 100;

struct BuiltIn {
    name: &'static str,
    changes: &'static [(Knob, i64)],
    fps: i64,
}

const BUILT_IN: [BuiltIn; 8] = [
    BuiltIn {
        name: NATURAL,
        changes: &[],
        fps: DEFAULT_FPS,
    },
    BuiltIn {
        name: "Warm",
        changes: &[
            (Knob::Warmth, WARM),
            (Knob::Saturation, 105),
            (Knob::Skin, 20),
        ],
        fps: DEFAULT_FPS,
    },
    BuiltIn {
        name: "Extra warm",
        changes: &[
            (Knob::Warmth, EXTRA_WARM),
            (Knob::Saturation, 110),
            (Knob::Skin, 30),
        ],
        fps: DEFAULT_FPS,
    },
    BuiltIn {
        name: "Cool",
        changes: &[(Knob::Warmth, COOL), (Knob::Contrast, 105)],
        fps: DEFAULT_FPS,
    },
    BuiltIn {
        name: "Less grain",
        changes: &[
            (Knob::Shadows, SHADOWS_LIFTED),
            (Knob::Denoise, GRAIN_AVERAGED),
        ],
        fps: LOW_LIGHT_FPS,
    },
    BuiltIn {
        name: "Less grain · warm",
        changes: &[
            (Knob::Shadows, SHADOWS_LIFTED),
            (Knob::Denoise, GRAIN_AVERAGED),
            (Knob::Warmth, EXTRA_WARM),
            (Knob::Saturation, 105),
            (Knob::Skin, 20),
        ],
        fps: LOW_LIGHT_FPS,
    },
    BuiltIn {
        name: "Soft",
        changes: &[
            (Knob::Denoise, 60),
            (Knob::Sharpness, -50),
            (Knob::Skin, 30),
        ],
        fps: DEFAULT_FPS,
    },
    BuiltIn {
        name: "Crisp",
        changes: &[
            (Knob::Sharpness, 40),
            (Knob::Contrast, 110),
            (Knob::Saturation, 105),
        ],
        fps: DEFAULT_FPS,
    },
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Preset {
    pub name: String,
    pub own: bool,
    pub picture: Picture,
}

impl Preset {
    #[must_use]
    pub(super) fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "own": self.own,
            "values": self.picture.values_json(),
            "fps": self.picture.fps,
        })
    }
}

#[must_use]
pub(super) fn built_in_named(name: &str) -> Option<&'static str> {
    BUILT_IN
        .iter()
        .map(|preset| preset.name)
        .find(|built_in| built_in.eq_ignore_ascii_case(name))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Presets {
    own: BTreeMap<String, Picture>,
    order: Vec<String>,
}

impl Presets {
    #[must_use]
    pub(super) fn from_setting(setting: &CameraSetting) -> Presets {
        let own = setting
            .presets
            .iter()
            .filter(|(name, _)| built_in_named(name).is_none())
            .map(|(name, numbers)| {
                let fps = numbers.get(FPS_KEY).copied();
                (name.clone(), Picture::from_numbers(numbers, fps))
            })
            .collect();
        Presets {
            own,
            order: setting.order.clone(),
        }
    }

    #[must_use]
    pub(super) fn arranged(&self) -> Vec<Preset> {
        let built_in = BUILT_IN.iter().map(|preset| Preset {
            name: preset.name.to_string(),
            own: false,
            picture: Picture::with(preset.changes, preset.fps),
        });
        let own = self.own.iter().map(|(name, &picture)| Preset {
            name: name.clone(),
            own: true,
            picture,
        });
        let mut presets: Vec<Preset> = built_in.chain(own).collect();
        presets.sort_by_key(|preset| {
            let place = self.order.iter().position(|placed| *placed == preset.name);
            place.unwrap_or(self.order.len())
        });
        presets
    }

    #[must_use]
    pub(super) fn named(&self, name: &str) -> Option<Preset> {
        self.arranged()
            .into_iter()
            .find(|preset| preset.name == name)
    }

    #[must_use]
    pub(super) fn is_own(&self, name: &str) -> bool {
        self.own.contains_key(name)
    }

    #[must_use]
    pub(super) fn order_placing(&self, name: &str, before: Option<&str>) -> Option<Vec<String>> {
        let mut names: Vec<String> = self
            .arranged()
            .into_iter()
            .map(|preset| preset.name)
            .collect();
        let from = names.iter().position(|placed| placed == name)?;
        let moved = names.remove(from);
        let to = match before {
            Some(next) => names.iter().position(|placed| placed == next)?,
            None => names.len(),
        };
        names.insert(to, moved);
        Some(names)
    }

    #[must_use]
    pub(super) fn order_without(&self, name: &str) -> Option<Vec<String>> {
        self.order.iter().any(|placed| placed == name).then(|| {
            self.order
                .iter()
                .filter(|placed| *placed != name)
                .cloned()
                .collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(presets: &Presets) -> Vec<String> {
        presets
            .arranged()
            .into_iter()
            .map(|preset| preset.name)
            .collect()
    }

    fn setting_with(own: &[&str], order: &[&str]) -> CameraSetting {
        CameraSetting {
            presets: own
                .iter()
                .map(|name| (name.to_string(), BTreeMap::from([("warmth".into(), 10)])))
                .collect(),
            order: order.iter().map(ToString::to_string).collect(),
            ..CameraSetting::default()
        }
    }

    #[test]
    fn names_missing_from_the_order_follow_built_ins_first_then_own_ones() {
        let presets = Presets::from_setting(&setting_with(&["Desk", "Attic"], &["Desk", "Cool"]));
        assert_eq!(
            names(&presets),
            [
                "Desk",
                "Cool",
                "Natural",
                "Warm",
                "Extra warm",
                "Less grain",
                "Less grain · warm",
                "Soft",
                "Crisp",
                "Attic"
            ]
        );
    }

    #[test]
    fn a_preset_moves_before_another_or_to_the_end() {
        let presets = Presets::from_setting(&setting_with(&["Desk"], &[]));
        let order = presets.order_placing("Desk", Some("Natural")).unwrap();
        assert_eq!(order.first().map(String::as_str), Some("Desk"));
        let order = presets.order_placing("Natural", None).unwrap();
        assert_eq!(order.last().map(String::as_str), Some("Natural"));
        assert_eq!(presets.order_placing("Gone", None), None);
        assert_eq!(presets.order_placing("Desk", Some("Gone")), None);
        assert_eq!(presets.order_placing("Desk", Some("Desk")), None);
    }

    #[test]
    fn an_own_preset_with_a_built_in_name_is_ignored() {
        let presets = Presets::from_setting(&setting_with(&["warm"], &[]));
        assert!(!presets.is_own("warm"));
        assert_eq!(names(&presets).len(), BUILT_IN.len());
    }

    #[test]
    fn less_grain_runs_slower_and_its_values_are_in_range() {
        let less_grain = Presets::default().named("Less grain").unwrap();
        assert_eq!(less_grain.picture.fps, 15);
        assert_eq!(less_grain.picture.value(Knob::Shadows), 100);
        assert_eq!(less_grain.picture.value(Knob::Denoise), 100);
        assert_eq!(less_grain.picture.value(Knob::Saturation), 100);
    }
}
