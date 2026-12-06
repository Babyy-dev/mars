use serde_json::{Value, json};

use crate::mailbox::CmdError;
use crate::modules::theme::settings_file::{BAR_ZERO_ICON, Entry};

#[derive(Debug, PartialEq, Eq)]
pub(super) struct ZeroIcon {
    pub key: &'static str,
    pub name: &'static str,
    pub glyph: &'static str,
}

const fn icon(key: &'static str, name: &'static str, glyph: &'static str) -> ZeroIcon {
    ZeroIcon { key, name, glyph }
}

#[rustfmt::skip]
const ZERO_ICONS: [ZeroIcon; 20] = [
    icon("book",       "Book",           "\u{f405}"),
    icon("zero",       "Zero",           "0"),
    icon("mars",       "Mars",           "\u{100000}"),
    icon("home",       "Home",           "\u{f46d}"),
    icon("star",       "Star",           "\u{f41e}"),
    icon("rocket",     "Rocket",         "\u{f427}"),
    icon("flame",      "Flame",          "\u{f490}"),
    icon("light_bulb", "Light bulb",     "\u{f400}"),
    icon("beaker",     "Beaker",         "\u{f499}"),
    icon("pin",        "Pin",            "\u{f435}"),
    icon("bookmark",   "Bookmark",       "\u{f461}"),
    icon("gift",       "Gift",           "\u{f436}"),
    icon("briefcase",  "Briefcase",      "\u{f491}"),
    icon("code",       "Code",           "\u{f44f}"),
    icon("terminal",   "Terminal",       "\u{f489}"),
    icon("box",        "Box",            "\u{f487}"),
    icon("folder",     "Folder",         "\u{f413}"),
    icon("signpost",   "Signpost",       "\u{f45d}"),
    icon("cap",        "Graduation cap", "\u{f494}"),
    icon("wrench",     "Wrench",         "\u{f425}"),
];

const DEFAULT: &ZeroIcon = &ZERO_ICONS[0];

impl ZeroIcon {
    #[must_use]
    fn named(key: &str) -> Option<&'static ZeroIcon> {
        ZERO_ICONS.iter().find(|icon| icon.key == key)
    }

    #[must_use]
    pub(super) fn in_effect(saved: Option<&str>) -> &'static ZeroIcon {
        saved.and_then(ZeroIcon::named).unwrap_or(DEFAULT)
    }

    pub(super) fn entry(asked: &Value) -> Result<Entry, CmdError> {
        let icon = asked.as_str().and_then(ZeroIcon::named).ok_or_else(|| {
            CmdError::bad_request(format!("{BAR_ZERO_ICON}: one of the zero_icons keys"))
        })?;
        Ok(Entry::Text(icon.key.to_string()))
    }

    #[must_use]
    pub(super) fn listed() -> Value {
        ZERO_ICONS
            .iter()
            .map(|icon| json!({"key": icon.key, "name": icon.name, "glyph": icon.glyph}))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn the_default_is_the_book_the_bar_always_showed() {
        assert_eq!(ZeroIcon::in_effect(None).glyph, "\u{f405}");
        assert_eq!(ZeroIcon::in_effect(Some("comet")), DEFAULT);
        assert_eq!(ZeroIcon::in_effect(Some("rocket")).glyph, "\u{f427}");
    }

    #[test]
    fn keys_and_glyphs_are_each_offered_once() {
        let keys: BTreeSet<&str> = ZERO_ICONS.iter().map(|icon| icon.key).collect();
        let glyphs: BTreeSet<&str> = ZERO_ICONS.iter().map(|icon| icon.glyph).collect();
        assert_eq!(
            (keys.len(), glyphs.len()),
            (ZERO_ICONS.len(), ZERO_ICONS.len())
        );
        assert_eq!(
            ZeroIcon::listed().as_array().map(Vec::len),
            Some(ZERO_ICONS.len())
        );
    }

    #[test]
    fn only_a_listed_key_is_taken() {
        assert_eq!(
            ZeroIcon::entry(&json!("zero")).unwrap(),
            Entry::Text("zero".into())
        );
        for wrong in [json!("\u{f405}"), json!("comet"), json!(0), json!(null)] {
            assert_eq!(
                ZeroIcon::entry(&wrong).unwrap_err().code,
                "bad_request",
                "{wrong}"
            );
        }
    }
}
