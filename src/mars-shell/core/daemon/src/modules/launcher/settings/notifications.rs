use super::sources::Sources;
use super::toggle::Toggle;
use crate::modules::launcher::things::Thing;

const GLYPH_DND: &str = "\u{F009B}";

pub(super) fn things(sources: &dyn Sources) -> Vec<Thing> {
    let Some(on) = sources.dnd() else {
        return vec![];
    };
    let do_not_disturb = Toggle {
        name: "Do Not Disturb",
        kind: "Notifications",
        on,
        words: "do not disturb dnd notifications focus quiet silence",
        stated_words: "do not disturb dnd notifications focus",
        glyph_on: GLYPH_DND,
        glyph_off: GLYPH_DND,
        key: "dnd",
        stated_key: "dnd-stated",
        command: "notify.dnd",
        sub: String::new(),
    };
    Vec::from(do_not_disturb.things())
}
