use serde_json::json;

use crate::modules::launcher::act::Act;
use crate::modules::launcher::things::Thing;

pub(super) struct Toggle<'a> {
    pub name: &'a str,
    pub kind: &'a str,
    pub on: bool,
    pub words: &'a str,
    pub stated_words: &'a str,
    pub glyph_on: &'a str,
    pub glyph_off: &'a str,
    pub key: &'a str,
    pub stated_key: &'a str,
    pub command: &'a str,
    pub sub: String,
}

impl Toggle<'_> {
    pub(super) fn things(self) -> [Thing; 2] {
        let (now, after) = if self.on {
            ("On", "Off")
        } else {
            ("Off", "On")
        };
        let turn = Thing::new(format!("Turn {} {after}", self.name), self.kind, self.words)
            .glyph(if self.on {
                self.glyph_off
            } else {
                self.glyph_on
            })
            .sub(self.sub.clone())
            .verbs(&[if self.on { "off" } else { "on" }])
            .key(self.key.to_string())
            .act(Act::command(self.command, json!({"on": !self.on})));
        let stated = Thing::new(
            format!("{} Is Already {now}", self.name),
            self.kind,
            self.stated_words,
        )
        .glyph(if self.on {
            self.glyph_on
        } else {
            self.glyph_off
        })
        .sub(self.sub)
        .verbs(&[if self.on { "on" } else { "off" }])
        .stated()
        .key(self.stated_key.to_string());
        [turn, stated]
    }
}

pub(super) fn stated(title: &str, kind: &str, words: &str, key: &str) -> Thing {
    Thing::new(title.to_string(), kind, words)
        .stated()
        .key(format!("{key}-stated"))
}
