use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::endpoints::{Endpoint, Kind, Level, Read};
use crate::util::py;

const VOLUME: [&str; 3] = ["\u{F057F}", "\u{F0580}", "\u{F057E}"];
const VOLUME_OFF: &str = "\u{F075F}";
const MIC: &str = "\u{F036C}";
const MIC_OFF: &str = "\u{F036D}";
const CHECK: &str = "\u{F012C}";
const SPEAKER: &str = "\u{F04C3}";
const BAR_VOLUME: [&str; 3] = ["\u{F026}", "\u{F027}", "\u{F028}"];
const BAR_MUTED: &str = "\u{EEE8}";

const SILENT_BELOW: f64 = 0.005;
const LOW_BELOW: f64 = 0.34;
const MEDIUM_BELOW: f64 = 0.67;
const BAR_STEP_NUDGE: f64 = 1e-9;

fn device_glyph(icon: &str) -> &'static str {
    match icon {
        "headphones" => "\u{F02CB}",
        "headset" => "\u{F02CE}",
        "hdmi" => "\u{F0379}",
        "bluetooth" => "\u{F00B0}",
        "usb" => "\u{F0553}",
        "mic" => MIC,
        "app" => "\u{F075A}",
        _ => SPEAKER,
    }
}

pub(super) fn volume_glyph(volume: f64, muted: bool) -> &'static str {
    if muted || volume <= SILENT_BELOW {
        return VOLUME_OFF;
    }
    if volume < LOW_BELOW {
        VOLUME[0]
    } else if volume < MEDIUM_BELOW {
        VOLUME[1]
    } else {
        VOLUME[2]
    }
}

pub(super) fn percent(volume: f64) -> String {
    format!("{}%", py::round(volume * 100.0))
}

fn bar_volume_glyph(volume: f64) -> &'static str {
    let steps = volume * 3.0 - BAR_STEP_NUDGE;
    if steps >= 2.0 {
        BAR_VOLUME[2]
    } else if steps >= 1.0 {
        BAR_VOLUME[1]
    } else {
        BAR_VOLUME[0]
    }
}

fn bar(level: Level) -> Value {
    if level.muted {
        return json!({"glyph": BAR_MUTED, "tooltip": "Muted"});
    }
    let tooltip = format!("Volume: {}%", py::round(level.volume * 100.0));
    json!({"glyph": bar_volume_glyph(level.volume), "tooltip": tooltip})
}

struct Section<'a> {
    kind: Kind,
    node: u32,
    name: &'a str,
    label: Option<&'a str>,
    level: Level,
    listed: bool,
}

fn section_level(section: &Section) -> Value {
    let Level { volume, muted } = section.level;
    let glyph = match (section.kind, muted) {
        (Kind::Source, true) => MIC_OFF,
        (Kind::Source, false) => MIC,
        (Kind::Sink | Kind::Stream | Kind::Recording, _) => volume_glyph(volume, muted),
    };
    let tip = if muted { "Unmute" } else { "Mute" };
    json!({"node": section.node, "name": section.name, "label": section.label, "volume": volume,
           "muted": muted, "percent": percent(volume), "glyph": glyph, "tip": tip,
           "listed": section.listed})
}

fn default_section(kind: Kind, items: &[Endpoint], default: Option<u32>, level: Level) -> Value {
    let Some(node) = default else {
        return Value::Null;
    };
    let section = match items.iter().find(|e| e.id == node) {
        Some(e) => Section {
            kind,
            node,
            name: &e.name,
            label: Some(&e.label),
            level: Level {
                volume: e.volume,
                muted: e.muted,
            },
            listed: true,
        },
        None => Section {
            kind,
            node,
            name: "",
            label: None,
            level,
            listed: false,
        },
    };
    section_level(&section)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Status {
    Ready,
    Connecting,
    Missing,
}

pub(super) fn state(read: &Read, status: Status) -> Value {
    if status != Status::Ready {
        let connecting = status == Status::Connecting;
        return json!({"ready": false, "connecting": connecting, "missing": !connecting,
                      "sink": null, "source": null, "bar": null});
    }
    let sink = default_section(Kind::Sink, &read.sinks, read.default_sink, read.level_sink);
    let source = default_section(
        Kind::Source,
        &read.sources,
        read.default_source,
        read.level_source,
    );
    json!({"ready": true, "connecting": false, "missing": false, "sink": sink,
           "source": source, "bar": bar(read.level_sink)})
}

pub(super) fn devices(items: &[Endpoint], default: Option<u32>) -> Vec<Value> {
    let mut names_seen = BTreeSet::new();
    items
        .iter()
        .map(|e| {
            let id = if names_seen.insert(e.name.clone()) {
                e.name.clone()
            } else {
                format!("{}#{}", e.name, e.id)
            };
            let is_default = Some(e.id) == default;
            json!({"id": id, "node": e.id, "name": e.name, "label": e.label, "icon": e.icon,
                   "glyph": device_glyph(e.icon), "default": is_default,
                   "check": if is_default { CHECK } else { "" }})
        })
        .collect()
}

pub(super) fn streams(items: &[Endpoint], icons: &dyn Fn(&Endpoint) -> Vec<String>) -> Vec<Value> {
    let count = |label: &str| items.iter().filter(|e| e.label == label).count();
    items
        .iter()
        .map(|e| {
            let title = if count(&e.label) > 1 && !e.detail.is_empty() {
                &e.detail
            } else {
                &e.label
            };
            let detail = if e.detail.is_empty() {
                Value::Null
            } else {
                Value::from(e.detail.clone())
            };
            let value = if e.muted {
                "Muted".to_string()
            } else {
                percent(e.volume)
            };
            json!({"id": e.id.to_string(), "node": e.id, "label": e.label, "title": title,
                   "detail": detail, "icons": icons(e), "glyph": device_glyph("app"),
                   "volume": e.volume, "muted": e.muted, "value": value, "pid": e.pid,
                   "serial": e.serial,
                   "running": true, "balance": e.balance, "target": e.target})
        })
        .collect()
}
