use serde_json::{Value, json};

use super::glyphs::GLYPH_EARTH;
use super::profile::Profile;
use super::status::{Status, StatusKind};

pub(in crate::modules::vpn) const WARP_PROVIDER: &str = "Cloudflare";
pub(in crate::modules::vpn) const WARP_NAME: &str = "warp";
pub(in crate::modules::vpn) const WARP_OFFER: &str = "offer/warp";
pub(super) const WARP_TITLE: &str = "Cloudflare WARP";
pub(super) const WARP_VALUE: &str = "Free";
pub(super) const WARP_PAGE: &str = "warp";

pub(in crate::modules::vpn) fn warp_profile(ps: &[Profile]) -> Option<&Profile> {
    ps.iter().find(|p| p.provider == WARP_PROVIDER)
}

pub(in crate::modules::vpn) fn warp(ps: &[Profile], st: &Status) -> Value {
    let Some(warp) = warp_profile(ps) else {
        return json!({"place": WARP_OFFER, "action": "Add and Connect"});
    };
    let on_warp = st.kind != StatusKind::Off && st.name.as_deref() == Some(warp.name.as_str());
    json!({"place": warp.key(), "action": if on_warp { "" } else { "Connect" }})
}

pub(super) fn warp_offer_row(here: Option<&str>) -> Value {
    json!({"id": WARP_OFFER, "kind": "server", "parent": null, "provider": WARP_PROVIDER, "title": WARP_TITLE,
        "glyph": GLYPH_EARTH, "search": WARP_TITLE.to_lowercase(), "cities": 0,
        "here": here == Some(WARP_OFFER), "pending": false,
        "value": WARP_VALUE, "about": WARP_PAGE, "offer": true})
}
