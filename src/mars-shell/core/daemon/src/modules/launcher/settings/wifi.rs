use serde_json::json;

use super::ONE_OF_MANY;
use super::sources::Network;
use super::sources::Sources;
use super::toggle::Toggle;
use crate::modules::launcher::act::Act;
use crate::modules::launcher::things::Thing;

pub(super) const WORDS: &str = "wifi wi-fi wireless internet network wlan";
const GLYPH_ON: &str = "\u{F0928}";
const GLYPH_OFF: &str = "\u{F092E}";
const CONNECTED_WEIGHT: f64 = ONE_OF_MANY + 0.02;
const NEEDS_PASSWORD_WEIGHT: f64 = ONE_OF_MANY * 0.95;

pub(super) fn things(sources: &dyn Sources) -> Vec<Thing> {
    let Some(wifi) = sources.wifi() else {
        return vec![];
    };
    let sub = match (&wifi.connected_to, wifi.off) {
        (_, true) => String::new(),
        (Some(network), false) => format!("Connected to {network}"),
        (None, false) => "Not connected".into(),
    };
    let power = Toggle {
        name: "Wi-Fi",
        kind: "Wi-Fi",
        on: !wifi.off,
        words: WORDS,
        stated_words: WORDS,
        glyph_on: GLYPH_ON,
        glyph_off: GLYPH_OFF,
        key: "wifi-power",
        stated_key: "wifi-stated",
        command: "wifi.power",
        sub,
    };
    let mut found = Vec::from(power.things());
    if !wifi.off {
        found.extend(wifi.networks.iter().map(network_thing));
    }
    found
}

fn network_thing(network: &Network) -> Thing {
    let words = format!("{WORDS} {}", network.name);
    let key = format!("wifi:{}", network.name);
    if network.connected {
        return Thing::new(format!("Disconnect from {}", network.name), "Wi-Fi", &words)
            .glyph(GLYPH_OFF)
            .verbs(&["disconnect", "off"])
            .weight(CONNECTED_WEIGHT)
            .key(key)
            .act(Act::command("wifi.disconnect", json!({})));
    }
    if network.joins {
        return Thing::new(format!("Join {}", network.name), "Wi-Fi", &words)
            .glyph(GLYPH_ON)
            .verbs(&["connect"])
            .weight(ONE_OF_MANY)
            .key(key)
            .act(Act::command("wifi.join", json!({"network": network.path})));
    }
    Thing::new(format!("Join {}…", network.name), "Wi-Fi", &words)
        .glyph(GLYPH_ON)
        .sub("Asks for its password in the Wi-Fi panel".into())
        .verbs(&["connect"])
        .weight(NEEDS_PASSWORD_WEIGHT)
        .key(key)
        .act(Act::open_panel("wifi", &[]))
}
