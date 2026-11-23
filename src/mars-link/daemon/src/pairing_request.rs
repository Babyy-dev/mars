use mars_link_pointer::Screen;
use mars_link_pointer::Units;
use serde::Deserialize;
use serde_json::Value;

use crate::pointers::ScreenRow;
use crate::pointers::screen_row;

const LONGEST_MODEL_CHARS: usize = 64;

#[derive(Deserialize)]
struct Description {
    #[serde(default)]
    model: String,
    #[serde(default)]
    screen: Option<Value>,
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Asker {
    pub(crate) model: String,
    pub(crate) screen: ScreenRow,
    pub(crate) display: Option<Value>,
}

impl Asker {
    pub(crate) fn described(bytes: &[u8]) -> Asker {
        let Ok(description) = serde_json::from_slice::<Description>(bytes) else {
            return Asker::default();
        };
        let told = description.screen.and_then(|body| {
            let screen = serde_json::from_value::<Screen>(body.clone()).ok()?;
            Some((body, screen))
        });
        let screen = told
            .as_ref()
            .map(|(_, screen)| screen_row(screen, Units::Android))
            .unwrap_or_default();
        let display = told.map(|(body, _)| body);
        Asker {
            model: description
                .model
                .trim()
                .chars()
                .filter(|character| !character.is_control())
                .take(LONGEST_MODEL_CHARS)
                .collect(),
            screen,
            display,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pointers::Edges;

    #[test]
    fn an_old_device_says_nothing_and_a_new_one_its_model_and_screen() {
        assert_eq!(Asker::described(b""), Asker::default());
        let asker = Asker::described(
            br#"{"model":" SM-S938B ","screen":{"width":1440,"height":3120,"rotation":0,
               "density":560,"xdpi":500.0,"ydpi":500.0,"corners":[140,140,140,140],
               "cutouts":[{"left":690,"top":40,"right":750,"bottom":100}],"folds":[]}}"#,
        );
        assert_eq!(asker.model, "SM-S938B");
        let screen = asker.screen;
        assert_eq!(
            (screen.width, screen.height, screen.rotation),
            (411, 891, 0)
        );
        assert!(
            (screen.width_mm - 73.152).abs() < 0.01,
            "{}",
            screen.width_mm
        );
        assert_eq!(screen.corners, vec![40, 40, 40, 40]);
        let cutout = Edges {
            left: 197,
            top: 11,
            right: 214,
            bottom: 29,
        };
        assert_eq!(screen.cutouts, vec![cutout]);
        assert!(screen.folds.is_empty());
    }

    #[test]
    fn a_screen_that_does_not_add_up_is_left_out_but_the_model_stays() {
        let asker = Asker::described(br#"{"model":"Tab","screen":{"width":0,"height":10}}"#);
        assert_eq!(asker.model, "Tab");
        assert_eq!(asker.screen, ScreenRow::default());
    }
}
