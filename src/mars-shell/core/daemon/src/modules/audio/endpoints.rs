use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::cbrt;
use super::pod::Pod;
use super::pw::{self, Dict, Model};
use crate::modules::sounds::SYSTEM_SOUND_PROPERTY;

const LINK_DAEMON_BINARY: &str = "mars-link";
const LINK_GROUP_SHOWN: [&str; 2] = ["mars-link.together", "mars.microphone"];
const KEEPS_MICROPHONE_WARM: &str = "mars.microphone.warm";
const ROUTE_UNAVAILABLE: i64 = 1;
const NODE_RUNNING: i32 = 3;
const PROP_MUTE: u32 = 0x1_0004;
const PROP_CHANNEL_VOLUMES: u32 = 0x1_0008;
const ROUTE_KEYS: [&str; 14] = [
    "",
    "index",
    "direction",
    "device",
    "name",
    "description",
    "priority",
    "available",
    "info",
    "profiles",
    "props",
    "devices",
    "profile",
    "save",
];
const ROUTE_DEVICE: u32 = 3;
const ROUTE_PROPS: u32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Kind {
    Sink,
    Source,
    Stream,
    Recording,
}

impl Kind {
    fn class(self) -> &'static str {
        match self {
            Kind::Sink => pw::SINK,
            Kind::Source => pw::SOURCE,
            Kind::Stream => pw::STREAM,
            Kind::Recording => pw::RECORDING,
        }
    }

    #[must_use]
    pub(super) fn is_app(self) -> bool {
        matches!(self, Kind::Stream | Kind::Recording)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Endpoint {
    pub id: u32,
    pub kind: Kind,
    pub name: String,
    pub label: String,
    pub icon: &'static str,
    pub volume: f64,
    pub muted: bool,
    pub detail: String,
    pub icon_name: String,
    pub app_id: String,
    pub offered: bool,
    pub pid: Option<i64>,
    pub serial: Option<u64>,
    pub balance: f64,
    pub target: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct DeviceIn {
    pub props: Dict,
    pub routes: Vec<Map<String, Value>>,
}

fn scalar(p: &Pod) -> Value {
    match p {
        Pod::Bool(b) => Value::Bool(*b),
        Pod::Id(v) => Value::from(*v),
        Pod::Int(v) => Value::from(*v),
        Pod::Long(v) => Value::from(*v),
        Pod::Float(v) => Value::from(f64::from(*v)),
        Pod::Double(v) => Value::from(*v),
        Pod::Str(s) => Value::String(s.clone()),
        _ => Value::Null,
    }
}

pub(super) fn route_fields(route: &Pod) -> Map<String, Value> {
    let mut out = Map::new();
    if let Pod::Object { props, .. } = route {
        for (k, v) in props {
            let Some(name) = ROUTE_KEYS.get(*k as usize).filter(|n| !n.is_empty()) else {
                continue;
            };
            let value = match v {
                Pod::Struct(items) => Value::Array(items.iter().map(scalar).collect()),
                other => scalar(other),
            };
            out.insert(name.to_string(), value);
        }
    }
    out
}

fn device_in(d: &pw::Device) -> DeviceIn {
    DeviceIn {
        props: d.props.clone(),
        routes: d.routes.iter().map(route_fields).collect(),
    }
}

pub(super) fn cubic(linear: f64) -> f64 {
    if linear <= 0.0 {
        0.0
    } else {
        cbrt::cbrt(linear)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Level {
    pub volume: f64,
    pub muted: bool,
}

fn level_in_props(props: &Pod) -> Option<Level> {
    let Some(Pod::Bool(muted)) = props.field(PROP_MUTE) else {
        return None;
    };
    let channels = props.field(PROP_CHANNEL_VOLUMES)?.floats()?;
    let first_channel = channels.first().copied().unwrap_or(0.0);
    Some(Level {
        volume: cubic(first_channel),
        muted: *muted,
    })
}

fn balance_in_props(props: &Pod) -> f64 {
    let Some(channels) = props.field(PROP_CHANNEL_VOLUMES).and_then(Pod::floats) else {
        return 0.0;
    };
    let [left, right] = channels.as_slice() else {
        return 0.0;
    };
    let (left, right) = (cubic(*left), cubic(*right));
    let louder = left.max(right);
    if louder <= 0.0 {
        return 0.0;
    }
    (right - left) / louder
}

fn volume_props(model: &Model, node: u32) -> Option<&Pod> {
    let n = model.nodes.get(&node)?;
    let dev = n
        .props
        .get("device.id")
        .and_then(|d| d.parse::<u32>().ok())
        .and_then(|d| model.devices.get(&d));
    let want = n
        .props
        .get("card.profile.device")
        .and_then(|d| d.parse::<i32>().ok());
    if let (Some(dev), Some(want)) = (dev, want) {
        let route_props = dev
            .routes
            .iter()
            .filter(|r| r.field(ROUTE_DEVICE).and_then(Pod::int) == Some(want))
            .filter_map(|r| r.field(ROUTE_PROPS))
            .find(|props| level_in_props(props).is_some());
        if route_props.is_some() {
            return route_props;
        }
    }
    n.params
        .iter()
        .find(|props| level_in_props(props).is_some())
}

fn mixer_level(model: &Model, node: u32) -> Option<Level> {
    volume_props(model, node).and_then(level_in_props)
}

#[must_use]
pub(super) fn balance(model: &Model, node: u32) -> f64 {
    volume_props(model, node).map_or(0.0, balance_in_props)
}

fn name_of(value: &str) -> Option<String> {
    match serde_json::from_str::<Value>(value).ok()? {
        Value::Object(o) => o.get("name")?.as_str().map(String::from),
        _ => None,
    }
}

#[must_use]
pub(super) fn node_named(model: &Model, kind: Kind, name: &str) -> Option<u32> {
    model
        .nodes
        .iter()
        .find(|(_, n)| {
            prop(&n.props, "media.class") == kind.class() && prop(&n.props, "node.name") == name
        })
        .map(|(id, _)| *id)
}

fn default_id(model: &Model, kind: Kind) -> Option<u32> {
    let key = match kind {
        Kind::Sink => "default.audio.sink",
        Kind::Source => "default.audio.source",
        Kind::Stream | Kind::Recording => return None,
    };
    let entry = model.default_metadata.get(key)?;
    if entry.ty.as_deref() != Some("Spa:String:JSON") {
        return None;
    }
    let name = name_of(&entry.value)?;
    model
        .nodes
        .iter()
        .filter(|(_, n)| {
            !n.props
                .get("media.class")
                .is_some_and(|c| c.starts_with("Stream/"))
        })
        .find(|(_, n)| n.props.get("node.name") == Some(&name))
        .map(|(id, _)| *id)
}

fn prop<'a>(p: &'a Dict, k: &str) -> &'a str {
    p.get(k).map_or("", String::as_str)
}

fn first_non_empty<'a>(items: &[&'a str]) -> &'a str {
    items.iter().find(|s| !s.is_empty()).copied().unwrap_or("")
}

fn route_for<'a>(p: &Dict, routes: &'a [Map<String, Value>]) -> Option<&'a Map<String, Value>> {
    let index = crate::util::py::int(p.get("card.profile.device")?)?;
    routes
        .iter()
        .find(|r| r.get("device").and_then(Value::as_i64) == Some(index))
}

fn available(p: &Dict, routes: Option<&[Map<String, Value>]>) -> bool {
    let Some(routes) = routes.filter(|r| !r.is_empty()) else {
        return true;
    };
    if !p.contains_key("card.profile.device") {
        return true;
    }
    route_for(p, routes)
        .is_some_and(|r| r.get("available").and_then(Value::as_i64) != Some(ROUTE_UNAVAILABLE))
}

fn info_of(route: &Map<String, Value>) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    let Some(Value::Array(info)) = route.get("info") else {
        return out;
    };
    let pairs = info.get(1..).unwrap_or(&[]);
    let mut i = 0;
    while i + 1 < pairs.len() {
        if let Value::String(k) = &pairs[i] {
            out.insert(k.clone(), pairs[i + 1].clone());
        }
        i += 2;
    }
    out
}

fn icon_of(kind: Kind, p: &Dict, dp: &Dict, route: Option<&Map<String, Value>>) -> &'static str {
    if kind.is_app() {
        return "app";
    }
    let port = route
        .and_then(|r| {
            info_of(r)
                .get("port.type")
                .and_then(Value::as_str)
                .map(String::from)
        })
        .unwrap_or_default();
    let hint = [
        port.as_str(),
        prop(p, "device.icon_name"),
        prop(dp, "device.icon-name"),
        prop(dp, "device.form-factor"),
    ]
    .join(" ")
    .to_lowercase();
    let has = |w: &str| hint.contains(w);
    if has("headset") || has("handsfree") {
        return "headset";
    }
    if has("headphone") {
        return "headphones";
    }
    if has("hdmi") || has("video-display") || has("displayport") {
        return "hdmi";
    }
    if prop(dp, "device.api") == "bluez5" || prop(p, "device.api") == "bluez5" {
        if ["speaker", "hifi", "portable", "car"]
            .iter()
            .any(|w| has(w))
        {
            return "speaker";
        }
        return "bluetooth";
    }
    if kind == Kind::Source {
        return "mic";
    }
    if prop(dp, "device.bus") == "usb" {
        return "usb";
    }
    "speaker"
}

fn label_of(kind: Kind, p: &Dict, dp: &Dict, route: Option<&Map<String, Value>>) -> String {
    let s = match kind {
        Kind::Stream | Kind::Recording => first_non_empty(&[
            prop(p, "application.name"),
            prop(p, "node.description"),
            prop(p, "node.name"),
            "App",
        ]),
        _ if prop(dp, "device.api") == "bluez5" || prop(p, "device.api") == "bluez5" => {
            first_non_empty(&[
                prop(dp, "device.alias"),
                prop(p, "node.description"),
                prop(dp, "device.description"),
                "Bluetooth",
            ])
        }
        _ if prop(dp, "device.bus") == "pci" || prop(p, "device.bus") == "pci" => {
            let desc = route
                .and_then(|r| r.get("description"))
                .and_then(Value::as_str)
                .unwrap_or("");
            first_non_empty(&[
                desc,
                prop(p, "device.profile.description"),
                prop(p, "node.nick"),
                prop(p, "node.description"),
                prop(p, "node.name"),
            ])
        }
        _ => first_non_empty(&[
            prop(p, "node.description"),
            prop(p, "node.nick"),
            prop(p, "node.name"),
        ]),
    };
    s.to_string()
}

fn endpoint(kind: Kind, id: u32, p: &Dict, dev: Option<&DeviceIn>) -> Endpoint {
    let empty = Dict::new();
    let dp = dev.map_or(&empty, |d| &d.props);
    let routes = dev.map(|d| d.routes.as_slice());
    let route = route_for(p, routes.unwrap_or(&[]));
    let mut e = Endpoint {
        id,
        kind,
        name: prop(p, "node.name").to_string(),
        label: label_of(kind, p, dp, route),
        icon: icon_of(kind, p, dp, route),
        volume: 0.0,
        muted: false,
        detail: String::new(),
        icon_name: String::new(),
        app_id: String::new(),
        offered: true,
        pid: None,
        serial: None,
        balance: 0.0,
        target: None,
    };
    if kind.is_app() {
        e.detail = prop(p, "media.name").to_string();
        e.icon_name = first_non_empty(&[
            prop(p, "application.icon-name"),
            prop(p, "application.process.binary"),
        ])
        .to_string();
        e.app_id = first_non_empty(&[
            prop(p, "application.id"),
            prop(p, "application.process.binary"),
        ])
        .to_string();
        e.pid = p.get("application.process.id").and_then(|s| s.parse().ok());
        e.serial = p.get("object.serial").and_then(|s| s.parse().ok());
    }
    let linking_devices =
        kind.is_app() && prop(p, "application.process.binary") == LINK_DAEMON_BINARY;
    e.offered = available(p, routes)
        && !linking_devices
        && (prop(p, "node.link-group").is_empty()
            || LINK_GROUP_SHOWN.contains(&prop(p, "node.name")))
        && prop(p, "node.name") != KEEPS_MICROPHONE_WARM
        && prop(p, "stream.capture.sink") != "true"
        && prop(p, SYSTEM_SOUND_PROPERTY) != "true";
    e
}

fn unique(items: &mut [Endpoint]) {
    let mut seen: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, e) in items.iter().enumerate() {
        seen.entry(e.label.clone()).or_default().push(i);
    }
    for same in seen.values().filter(|s| s.len() > 1) {
        for (n, i) in same.iter().enumerate() {
            items[*i].label = format!("{} {}", items[*i].label, n + 1);
        }
    }
}

pub(super) struct NodeIn<'a> {
    pub id: u32,
    pub props: &'a Dict,
    pub state: i32,
}

pub(super) fn endpoints(
    kind: Kind,
    nodes: &[NodeIn],
    devices: &BTreeMap<u32, DeviceIn>,
    default: Option<u32>,
    level: &dyn Fn(u32) -> Level,
) -> Vec<Endpoint> {
    let mut mine: Vec<&NodeIn> = nodes
        .iter()
        .filter(|n| prop(n.props, "media.class") == kind.class())
        .collect();
    mine.sort_by_key(|n| n.id);
    let mut out = Vec::new();
    for n in mine {
        if kind.is_app() && n.state != NODE_RUNNING {
            continue;
        }
        let dev_id = prop(n.props, "device.id");
        let dev = (!dev_id.is_empty() && dev_id.chars().all(|c| c.is_ascii_digit()))
            .then(|| dev_id.parse::<u32>().ok())
            .flatten()
            .and_then(|d| devices.get(&d));
        let mut e = endpoint(kind, n.id, n.props, dev);
        if e.offered || Some(e.id) == default {
            let Level { volume, muted } = level(e.id);
            (e.volume, e.muted) = (volume, muted);
            out.push(e);
        }
    }
    if !kind.is_app() {
        unique(&mut out);
    }
    out
}

#[derive(Default)]
pub(crate) struct Read {
    pub sinks: Vec<Endpoint>,
    pub sources: Vec<Endpoint>,
    pub streams: Vec<Endpoint>,
    pub recordings: Vec<Endpoint>,
    pub default_sink: Option<u32>,
    pub default_source: Option<u32>,
    pub level_sink: Level,
    pub level_source: Level,
}

fn target_name(model: &Model, target: &str) -> String {
    if !target.chars().all(|c| c.is_ascii_digit()) {
        return target.to_string();
    }
    model
        .nodes
        .values()
        .find(|n| prop(&n.props, "object.serial") == target)
        .map_or_else(
            || target.to_string(),
            |n| prop(&n.props, "node.name").to_string(),
        )
}

pub(super) fn read(model: &Model) -> Read {
    let devices: BTreeMap<u32, DeviceIn> = model
        .devices
        .iter()
        .map(|(id, d)| (*id, device_in(d)))
        .collect();
    let nodes: Vec<NodeIn> = model
        .nodes
        .iter()
        .map(|(id, n)| NodeIn {
            id: *id,
            props: &n.props,
            state: n.state,
        })
        .collect();
    let level = |id: u32| mixer_level(model, id).unwrap_or_default();
    let default_sink = default_id(model, Kind::Sink);
    let default_source = default_id(model, Kind::Source);
    let with_routing = |kind: Kind| {
        let mut apps = endpoints(kind, &nodes, &devices, None, &level);
        for app in &mut apps {
            app.balance = balance(model, app.id);
            app.target = model.targets.get(&app.id).map(|t| target_name(model, t));
        }
        apps
    };
    Read {
        sinks: endpoints(Kind::Sink, &nodes, &devices, default_sink, &level),
        sources: endpoints(Kind::Source, &nodes, &devices, default_source, &level),
        streams: with_routing(Kind::Stream),
        recordings: with_routing(Kind::Recording),
        default_sink,
        default_source,
        level_sink: default_sink.map(level).unwrap_or_default(),
        level_source: default_source.map(level).unwrap_or_default(),
    }
}
