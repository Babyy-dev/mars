use serde_json::Value;

use super::{BarSetting, Entry};
use crate::mailbox::CmdError;
use crate::modules::theme::choice::Choice;
use crate::modules::theme::settings_file::{BAR_BACKGROUND, BAR_SHAPE, BAR_SOLID};

const FULL: &str = "full";
const FLOATING: &str = "floating";
const ISLANDS: &str = "islands";
const LEGACY_GLASS: &str = "glass";
const LEGACY_ISLANDS: &str = "islands";
const DEFAULT_SOLID: bool = true;

pub(super) const SHAPES: Choice = Choice {
    key: BAR_SHAPE,
    names: &[FULL, FLOATING, ISLANDS],
    default: FULL,
};

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Look {
    pub shape: &'static str,
    pub solid: bool,
}

impl Look {
    #[must_use]
    pub(super) fn in_effect(chosen: &BarSetting) -> Look {
        if chosen.shape.is_none() && chosen.solid.is_none() {
            return Look::of_legacy(chosen.background.as_deref());
        }
        Look {
            shape: SHAPES.in_effect(chosen.shape.as_deref()),
            solid: chosen.solid.unwrap_or(DEFAULT_SOLID),
        }
    }

    fn of_legacy(background: Option<&str>) -> Look {
        match background {
            Some(LEGACY_GLASS) => Look {
                shape: FULL,
                solid: false,
            },
            Some(LEGACY_ISLANDS) => Look {
                shape: ISLANDS,
                solid: false,
            },
            _ => Look {
                shape: FULL,
                solid: DEFAULT_SOLID,
            },
        }
    }
}

pub(super) fn entries(
    args: &Value,
    current: &Look,
) -> Result<Vec<(&'static str, Entry)>, CmdError> {
    let shape = args
        .get(BAR_SHAPE)
        .map(|asked| SHAPES.entry(asked))
        .transpose()?;
    let solid = args.get(BAR_SOLID).map(solid_asked).transpose()?;
    if shape.is_none() && solid.is_none() {
        return Ok(Vec::new());
    }
    Ok(vec![
        (
            BAR_SHAPE,
            shape.unwrap_or_else(|| Entry::Text(current.shape.into())),
        ),
        (BAR_SOLID, Entry::Flag(solid.unwrap_or(current.solid))),
        (BAR_BACKGROUND, Entry::Absent),
    ])
}

fn solid_asked(asked: &Value) -> Result<bool, CmdError> {
    asked
        .as_bool()
        .ok_or_else(|| CmdError::bad_request(format!("{BAR_SOLID}: true or false")))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn saved_background(name: &str) -> BarSetting {
        BarSetting {
            background: Some(name.into()),
            ..BarSetting::default()
        }
    }

    #[test]
    fn nothing_saved_is_a_solid_full_bar() {
        assert_eq!(
            Look::in_effect(&BarSetting::default()),
            Look {
                shape: FULL,
                solid: true
            }
        );
    }

    #[test]
    fn a_legacy_background_is_read_as_a_shape_and_solidity() {
        for (background, shape, solid) in [
            ("opaque", FULL, true),
            ("glass", FULL, false),
            ("islands", ISLANDS, false),
            ("frosted", FULL, true),
        ] {
            assert_eq!(
                Look::in_effect(&saved_background(background)),
                Look { shape, solid },
                "{background}"
            );
        }
    }

    #[test]
    fn a_new_key_wins_over_a_legacy_background() {
        let shape = BarSetting {
            shape: Some("floating".into()),
            ..saved_background("glass")
        };
        assert_eq!(
            Look::in_effect(&shape),
            Look {
                shape: FLOATING,
                solid: true
            }
        );
        let solid = BarSetting {
            solid: Some(false),
            ..saved_background("islands")
        };
        assert_eq!(
            Look::in_effect(&solid),
            Look {
                shape: FULL,
                solid: false
            }
        );
    }

    #[test]
    fn an_unknown_saved_shape_reads_as_full() {
        let chosen = BarSetting {
            shape: Some("round".into()),
            ..BarSetting::default()
        };
        assert_eq!(Look::in_effect(&chosen).shape, FULL);
    }

    const GLASS_BAR: Look = Look {
        shape: FULL,
        solid: false,
    };

    #[test]
    fn setting_one_of_shape_and_solidity_saves_both_and_drops_the_legacy_background() {
        assert_eq!(
            entries(&json!({"shape": "floating"}), &GLASS_BAR).unwrap(),
            [
                (BAR_SHAPE, Entry::Text("floating".into())),
                (BAR_SOLID, Entry::Flag(false)),
                (BAR_BACKGROUND, Entry::Absent)
            ]
        );
        assert_eq!(
            entries(&json!({"solid": true}), &GLASS_BAR).unwrap(),
            [
                (BAR_SHAPE, Entry::Text("full".into())),
                (BAR_SOLID, Entry::Flag(true)),
                (BAR_BACKGROUND, Entry::Absent)
            ]
        );
        assert!(
            entries(&json!({"numbering": "from_one"}), &GLASS_BAR)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_name_or_flag_not_listed_is_refused() {
        for wrong in [
            json!({"shape": "round"}),
            json!({"shape": 1}),
            json!({"solid": "yes"}),
            json!({"solid": 1}),
            json!({"solid": null}),
        ] {
            assert_eq!(
                entries(&wrong, &GLASS_BAR).unwrap_err().code,
                "bad_request",
                "{wrong}"
            );
        }
    }
}
