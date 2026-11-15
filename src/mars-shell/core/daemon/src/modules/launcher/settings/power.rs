use serde_json::json;

use super::ONE_OF_MANY;
use super::sources::Power;
use super::sources::Sources;
use super::toggle::Toggle;
use crate::modules::launcher::act::Act;
use crate::modules::launcher::things::Thing;

const WORDS: &str = "power mode profile battery performance fan";
const GLYPH_HOTSPOT: &str = "\u{F0003}";
const ON_AC_NOTE: &str = "While plugged in, the charger keeps Performance";
const MODES: [(&str, &str, &str); 4] = [
    ("low-power", "Low power", "\u{F032A}"),
    ("quiet", "Quiet", "\u{F0594}"),
    ("balanced", "Balanced", "\u{F05D1}"),
    ("performance", "Performance", "\u{F04C5}"),
];

pub(super) fn things(sources: &dyn Sources) -> Vec<Thing> {
    let mut found = sources.power().map(|p| mode_things(&p)).unwrap_or_default();
    if let Some(on) = sources.hotspot() {
        let hotspot = Toggle {
            name: "Personal Hotspot",
            kind: "Wi-Fi",
            on,
            words: "hotspot tether tethering share internet personal access point",
            stated_words: "hotspot tether tethering share",
            glyph_on: GLYPH_HOTSPOT,
            glyph_off: GLYPH_HOTSPOT,
            key: "hotspot",
            stated_key: "hotspot-stated",
            command: "hotspot.power",
            sub: String::new(),
        };
        found.extend(hotspot.things());
    }
    found
}

fn mode_things(power: &Power) -> Vec<Thing> {
    let sub = if power.on_ac { ON_AC_NOTE } else { "" };
    power
        .choices
        .iter()
        .filter(|profile| **profile != power.current)
        .filter_map(|profile| {
            let (_, label, glyph) = MODES.iter().find(|(name, _, _)| name == profile)?;
            let thing = Thing::new(
                format!("{} Mode", py_title(label)),
                "Power",
                &format!("{WORDS} {label} saver low quiet"),
            )
            .glyph(glyph)
            .sub(sub.to_string())
            .weight(ONE_OF_MANY)
            .key(format!("mode:{profile}"))
            .act(Act::command("power.mode", json!({"name": profile})));
            Some(thing)
        })
        .collect()
}

#[must_use]
pub(crate) fn py_title(s: &str) -> String {
    let mut out = String::new();
    let mut after_letter = false;
    for c in s.chars() {
        if !c.is_alphabetic() {
            out.push(c);
            after_letter = false;
        } else if after_letter {
            out.extend(c.to_lowercase());
        } else {
            out.extend(c.to_uppercase());
            after_letter = true;
        }
    }
    out
}
