use serde_json::json;

use super::ONE_OF_MANY;
use super::sources::Device;
use super::sources::Sources;
use super::toggle::Toggle;
use crate::modules::launcher::act::Act;
use crate::modules::launcher::things::Thing;

pub(super) const WORDS: &str = "bluetooth bt wireless";
const GLYPH: &str = "\u{f294}";
const GLYPH_OFF: &str = "\u{F00B2}";
const GLYPH_CONNECT: &str = "\u{F00B1}";
const WORDS_BY_KIND: [(&str, &str); 8] = [
    (
        "Headphones",
        "headphones earbuds buds earphones headset audio",
    ),
    ("Headset", "headset headphones earbuds buds earphones audio"),
    ("Speaker", "speaker speakers audio"),
    ("Mouse", "mouse"),
    ("Keyboard", "keyboard"),
    ("Phone", "phone mobile"),
    ("Computer", "computer laptop"),
    ("Game Controller", "controller gamepad"),
];
#[cfg(test)]
const KIND_BY_ICON: [(&str, &str); 16] = [
    ("audio-headphones", "Headphones"),
    ("audio-headset", "Headset"),
    ("audio-card", "Speaker"),
    ("phone", "Phone"),
    ("modem", "Modem"),
    ("computer", "Computer"),
    ("input-keyboard", "Keyboard"),
    ("input-mouse", "Mouse"),
    ("input-tablet", "Tablet"),
    ("input-gaming", "Game Controller"),
    ("printer", "Printer"),
    ("camera-photo", "Camera"),
    ("camera-video", "Camera"),
    ("video-display", "Display"),
    ("network-wireless", "Network"),
    ("multimedia-player", "Media Player"),
];

#[cfg(test)]
pub(crate) fn bt_kind(icon: Option<&str>) -> &'static str {
    icon.and_then(|icon| KIND_BY_ICON.iter().find(|(known, _)| *known == icon))
        .map_or("Bluetooth Device", |(_, kind)| *kind)
}

pub(super) fn things(sources: &dyn Sources) -> Vec<Thing> {
    let Some(bluetooth) = sources.bluetooth() else {
        return vec![];
    };
    let power = Toggle {
        name: "Bluetooth",
        kind: "Bluetooth",
        on: bluetooth.powered,
        words: WORDS,
        stated_words: WORDS,
        glyph_on: GLYPH,
        glyph_off: GLYPH_OFF,
        key: "bt-power",
        stated_key: "bt-stated",
        command: "bluetooth.power",
        sub: String::new(),
    };
    let mut found = Vec::from(power.things());
    found.extend(
        bluetooth
            .devices
            .iter()
            .filter(|device| device.paired)
            .map(|device| device_thing(device, bluetooth.powered)),
    );
    found
}

fn device_thing(device: &Device, powered: bool) -> Thing {
    let kind_words = WORDS_BY_KIND
        .iter()
        .find(|(kind, _)| *kind == device.what)
        .map_or("", |(_, words)| *words);
    let words = format!("{WORDS} {} {kind_words}", device.name);
    let key = format!("bt:{}", device.path);
    if device.connected {
        return Thing::new(format!("Disconnect {}", device.name), "Bluetooth", &words)
            .glyph(GLYPH_OFF)
            .sub(device.what.clone())
            .verbs(&["disconnect", "off"])
            .weight(ONE_OF_MANY)
            .key(key)
            .act(Act::command(
                "bluetooth.disconnect",
                json!({"device": device.path}),
            ));
    }
    let power_first = if powered {
        Act::nothing()
    } else {
        Act::command("bluetooth.power", json!({"on": true}))
    };
    Thing::new(format!("Connect {}", device.name), "Bluetooth", &words)
        .glyph(GLYPH_CONNECT)
        .sub(device.what.clone())
        .verbs(&["connect", "on"])
        .weight(ONE_OF_MANY)
        .key(key)
        .act(
            power_first
                .then("bluetooth.connect", json!({"device": device.path}))
                .notify_failure("Bluetooth", format!("Couldn't connect {}", device.name)),
        )
}
