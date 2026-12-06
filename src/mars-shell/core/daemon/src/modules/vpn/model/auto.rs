use serde_json::{Map, Value, json};

use crate::util::py;

use super::files::{Files, s, strings};
use super::profile::{Profile, key_title, resolve};

pub(in crate::modules::vpn) const MOST_USED: &str = "most-used";
pub(in crate::modules::vpn) const LAST_USED: &str = "last-used";

impl Files {
    pub(in crate::modules::vpn) fn target(&self, ps: &[Profile]) -> Option<String> {
        if let Some(loc) = s(&self.state, "location")
            && !resolve(ps, Some(loc)).is_empty()
        {
            return Some(loc.to_string());
        }
        if let Some(last) = s(&self.state, "last")
            && ps.iter().any(|p| p.name == last)
        {
            return Some(format!("server/{last}"));
        }
        let full = ps.iter().find(|p| p.full).or(ps.first())?;
        Some(full.key())
    }

    fn on_unless_turned_off(&self, setting: &str) -> bool {
        self.state.get(setting).is_none_or(py::truthy)
    }

    pub(in crate::modules::vpn) fn auto_on(&self) -> bool {
        self.on_unless_turned_off("auto")
    }

    pub(in crate::modules::vpn) fn lan_on(&self) -> bool {
        self.on_unless_turned_off("lan")
    }

    pub(in crate::modules::vpn) fn auto_choice(&self, ps: &[Profile]) -> &str {
        match s(&self.state, "auto_place") {
            Some(LAST_USED) => LAST_USED,
            Some(chosen) if !resolve(ps, Some(chosen)).is_empty() => chosen,
            _ => MOST_USED,
        }
    }

    pub(in crate::modules::vpn) fn auto_target(&self, ps: &[Profile]) -> Option<String> {
        match self.auto_choice(ps) {
            LAST_USED => self.target(ps),
            MOST_USED => self.most_used(ps),
            chosen => Some(chosen.to_string()),
        }
    }

    fn most_used(&self, ps: &[Profile]) -> Option<String> {
        let target = self.target(ps);
        let used = self.state_object("used");
        let counted = used
            .into_iter()
            .flatten()
            .filter(|(key, _)| !resolve(ps, Some(key)).is_empty())
            .max_by_key(|(key, times)| {
                (
                    times.as_u64().unwrap_or(0),
                    target.as_deref() == Some(key.as_str()),
                )
            });
        match counted {
            Some((key, _)) => Some(key.clone()),
            None => target,
        }
    }
}

fn auto_footer(on: bool, title: &str) -> String {
    match (on, title) {
        (false, _) => "When on, the VPN connects by itself on Wi-Fi you haven't trusted, and turns off again on Wi-Fi you have.".into(),
        (true, "") => "Add a server first: Auto-Connect has nothing to connect to yet.".into(),
        (true, title) => format!("On Wi-Fi you haven't trusted, the VPN turns on and connects to {title}. It turns off again when you join a trusted network."),
    }
}

pub(in crate::modules::vpn) fn auto_connect(f: &Files, ps: &[Profile]) -> Map<String, Value> {
    let title_of = |key: Option<String>| {
        key.and_then(|k| key_title(ps, Some(&k)))
            .unwrap_or_default()
    };
    let on = f.auto_on();
    let title = title_of(f.auto_target(ps));
    let choices = if ps.is_empty() {
        json!([])
    } else {
        json!([
            {"id": MOST_USED, "title": "Most Used", "value": title_of(f.most_used(ps))},
            {"id": LAST_USED, "title": "Last Used", "value": title_of(f.target(ps))},
        ])
    };
    let fields = [
        ("auto_row", json!(if on { title.as_str() } else { "Off" })),
        ("auto_choice", json!(f.auto_choice(ps))),
        ("auto_footer", json!(auto_footer(on, &title))),
        ("auto_title", json!(title)),
        ("auto_choices", choices),
    ];
    fields
        .into_iter()
        .map(|(name, value)| (name.to_string(), value))
        .collect()
}

pub(in crate::modules::vpn) fn trusted(f: &Files) -> Vec<String> {
    strings(f.state.get("trusted"))
}
