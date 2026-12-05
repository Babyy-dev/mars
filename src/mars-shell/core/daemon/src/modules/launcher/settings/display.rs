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
    if let Some(now) = sources.night_light() {
        let night_light = Toggle {
            name: "Night Light",
            kind: "Display",
            on: now.on,
            words: "night light blue warm screen eyes",
            stated_words: "night light blue warm",
            glyph_on: GLYPH_NIGHT,
            glyph_off: GLYPH_NIGHT,
            key: "night",
            stated_key: "night-stated",
            command: "display.nightlight",
            sub: now.stated,
        };
        found.extend(night_light.things());
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::display::NightLightNow;

    struct NightOnly(NightLightNow);

    impl Sources for NightOnly {
        fn night_light(&self) -> Option<NightLightNow> {
            Some(self.0.clone())
        }
    }

    fn subs(on: bool, stated: &str) -> Vec<(String, String)> {
        let sources = NightOnly(NightLightNow {
            on,
            stated: stated.into(),
        });
        things(&sources)
            .into_iter()
            .map(|thing| (thing.title, thing.sub))
            .collect()
    }

    #[test]
    fn the_night_light_rows_say_until_when() {
        assert_eq!(
            subs(true, "On until 07:00"),
            [
                ("Turn Night Light Off".into(), "On until 07:00".into()),
                ("Night Light Is Already On".into(), "On until 07:00".into()),
            ]
        );
        assert_eq!(subs(false, "Off")[1].1, "Off");
    }
}
