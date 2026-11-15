use serde_json::json;

use super::ONE_OF_MANY;
use super::sources::Sources;
use super::sources::VpnPlace;
use super::toggle;
use crate::modules::launcher::act::Act;
use crate::modules::launcher::things::Thing;

const WORDS: &str = "vpn tunnel wireguard secure private";
const GLYPH: &str = "\u{F0582}";
const UP_VERBS: [&str; 2] = ["connect", "on"];
const DOWN_VERBS: [&str; 2] = ["disconnect", "off"];

pub(super) fn things(sources: &dyn Sources) -> Vec<Thing> {
    let Some(vpn) = sources.vpn() else {
        return vec![];
    };
    let change = if vpn.up {
        Thing::new("Disconnect VPN".into(), "VPN", WORDS)
            .sub(vpn.status.clone())
            .verbs(&DOWN_VERBS)
            .act(Act::command("vpn.down", json!({})))
    } else {
        Thing::new("Connect VPN".into(), "VPN", WORDS)
            .sub(vpn.target.clone().unwrap_or_default())
            .verbs(&UP_VERBS)
            .act(Act::command("vpn.up", json!({})))
    };
    let stated_title = if vpn.up {
        "VPN Is Already Connected"
    } else {
        "VPN Isn't Connected"
    };
    let mut found = vec![
        change.glyph(GLYPH).key("vpn".into()),
        toggle::stated(stated_title, "VPN", WORDS, "vpn")
            .glyph(GLYPH)
            .verbs(if vpn.up { &UP_VERBS } else { &DOWN_VERBS }),
    ];
    found.extend(vpn.places.iter().map(place_thing));
    found
}

fn place_thing(place: &VpnPlace) -> Thing {
    Thing::new(
        format!("Connect VPN to {}", place.title),
        "VPN",
        &format!("{WORDS} {}", place.words),
    )
    .glyph(GLYPH)
    .sub(place.provider.clone())
    .verbs(&UP_VERBS)
    .weight(ONE_OF_MANY)
    .key(format!("vpn:{}", place.key))
    .act(Act::command("vpn.up", json!({"place": place.key})))
}
