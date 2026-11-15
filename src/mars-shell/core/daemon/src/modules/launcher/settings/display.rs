use super::sources::Sources;
use super::toggle::Toggle;
use crate::modules::launcher::act::LevelAct;
use crate::modules::launcher::things::Thing;

const GLYPH_BRIGHTNESS: &str = "\u{F00DF}";
const GLYPH_NIGHT: &str = "\u{F0594}";

pub(super) fn things(sources: &dyn Sources) -> Vec<Thing> {
    let mut found = Vec::new();
    if let Some(level) = sources.backlight() {
        found.push(
            Thing::new(
                "Brightness".into(),
                "Display",
                "brightness bright screen display dim dimmer brighter",
            )
            .glyph(GLYPH_BRIGHTNESS)
            .level(level, LevelAct::Brightness)
            .key("brightness".into()),
        );
    }
    if let Some(on) = sources.night_light() {
        let night_light = Toggle {
            name: "Night Light",
            kind: "Display",
            on,
            words: "night light blue warm screen eyes hyprsunset",
            stated_words: "night light blue warm",
            glyph_on: GLYPH_NIGHT,
            glyph_off: GLYPH_NIGHT,
            key: "night",
            stated_key: "night-stated",
            command: "display.nightlight",
            sub: String::new(),
        };
        found.extend(night_light.things());
    }
    found
}
