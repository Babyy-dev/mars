use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::endpoints::{self, DeviceIn, Endpoint, Kind, Level, NodeIn, Read};
use super::pod::Pod;
use super::pw::Dict;
use super::view::{self, Status};

const GOLDENS: &str = include_str!("../../../../goldens/audio.jsonl");
const SPA_ID_INVALID: u64 = 0xffff_ffff;

fn dict(v: &Value) -> Dict {
    v.as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string()))
        .collect()
}

fn id(v: &Value) -> u32 {
    u32::try_from(v.as_u64().unwrap()).unwrap()
}

fn endpoint_json(e: &Endpoint) -> Value {
    json!({"id": e.id, "name": e.name, "label": e.label, "icon": e.icon, "volume": e.volume, "muted": e.muted,
           "detail": e.detail, "icon_name": e.icon_name, "app_id": e.app_id, "offered": e.offered})
}

fn level_json(level: Level) -> Value {
    json!({"volume": level.volume, "muted": level.muted})
}

fn cases(name: &str) -> impl Iterator<Item = Value> + '_ {
    GOLDENS
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(move |c| c["case"] == name)
}

#[test]
fn glyphs() {
    let mut n = 0;
    for c in cases("glyph") {
        let v = c["volume"].as_f64().unwrap();
        assert_eq!(
            view::volume_glyph(v, c["muted"].as_bool().unwrap()),
            c["glyph"],
            "{c}"
        );
        assert_eq!(view::percent(v), c["percent"], "{c}");
        n += 1;
    }
    assert!(n > 100, "{n}");
}

struct Input {
    ready: bool,
    status: Status,
    props: Vec<(u32, Dict, i32)>,
    devices: BTreeMap<u32, DeviceIn>,
    mixer: BTreeMap<u32, Level>,
    default_sink: Option<u32>,
    default_source: Option<u32>,
}

fn input(inp: &Value) -> Input {
    let ready = inp["ready"].as_bool().unwrap();
    let status = match (ready, inp["connecting"].as_bool().unwrap()) {
        (true, _) => Status::Ready,
        (false, true) => Status::Connecting,
        (false, false) => Status::Missing,
    };
    let nodes = inp["nodes"].as_array().unwrap();
    let props = nodes
        .iter()
        .map(|n| {
            let state = i32::try_from(n["state"].as_i64().unwrap()).unwrap();
            (id(&n["id"]), dict(&n["props"]), state)
        })
        .collect();
    let devices = inp["devices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            let routes = d["routes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r.as_object().unwrap().clone())
                .collect();
            let props = dict(&d["props"]);
            (id(&d["id"]), DeviceIn { props, routes })
        })
        .collect();
    let mixer = nodes
        .iter()
        .filter(|n| !n["mixer"].is_null())
        .map(|n| {
            let level = Level {
                volume: n["mixer"]["volume"].as_f64().unwrap(),
                muted: n["mixer"]["mute"].as_bool().unwrap(),
            };
            (id(&n["id"]), level)
        })
        .collect();
    let default = |class: &str| {
        inp["defaults"][class]
            .as_u64()
            .filter(|v| *v != 0 && *v != SPA_ID_INVALID && ready)
            .map(|v| u32::try_from(v).unwrap())
    };
    Input {
        ready,
        status,
        props,
        devices,
        mixer,
        default_sink: default("Audio/Sink"),
        default_source: default("Audio/Source"),
    }
}

fn read(input: &Input) -> Read {
    let nodes: Vec<NodeIn> = input
        .props
        .iter()
        .map(|(id, props, state)| NodeIn {
            id: *id,
            props,
            state: *state,
        })
        .collect();
    let level = |id: u32| input.mixer.get(&id).copied().unwrap_or_default();
    let list = |kind: Kind, default| {
        if input.ready {
            endpoints::endpoints(kind, &nodes, &input.devices, default, &level)
        } else {
            Vec::new()
        }
    };
    Read {
        sinks: list(Kind::Sink, input.default_sink),
        sources: list(Kind::Source, input.default_source),
        streams: list(Kind::Stream, None),
        recordings: Vec::new(),
        default_sink: input.default_sink,
        default_source: input.default_source,
        level_sink: input.default_sink.map(level).unwrap_or_default(),
        level_source: input.default_source.map(level).unwrap_or_default(),
    }
}

fn check_endpoints(r: &Read, out: &Value, what: &str) -> usize {
    let mut rows = 0;
    for (k, items) in [
        ("sinks", &r.sinks),
        ("sources", &r.sources),
        ("streams", &r.streams),
    ] {
        let got: Vec<Value> = items.iter().map(endpoint_json).collect();
        assert_eq!(Value::from(got), out[k], "{k} of {what}");
        rows += items.len();
    }
    assert_eq!(json!(r.default_sink), out["default_sink"], "{what}");
    assert_eq!(json!(r.default_source), out["default_source"], "{what}");
    assert_eq!(level_json(r.level_sink), out["level_sink"], "{what}");
    assert_eq!(level_json(r.level_source), out["level_source"], "{what}");
    rows
}

fn check_section(state: &Value, kind: Kind, r: &Read, view: &Value, what: &str) {
    let (kind, items, default) = match kind {
        Kind::Sink => ("sink", &r.sinks, r.default_sink),
        Kind::Source => ("source", &r.sources, r.default_source),
        Kind::Stream | Kind::Recording => unreachable!("apps have no section"),
    };
    let want = &view[kind];
    assert_eq!(
        Value::Bool(!items.is_empty()),
        want["shown"],
        "{kind} shown, {what}"
    );
    let section = &state[kind];
    let current = if section["listed"] == true {
        section["node"].clone()
    } else {
        Value::Null
    };
    assert_eq!(current, want["current"], "{kind} current, {what}");
    if !current.is_null() {
        let level = &want["level"];
        assert_eq!(section["percent"], level["value"], "{kind} level, {what}");
        assert_eq!(section["glyph"], level["glyph"], "{kind} level, {what}");
        assert_eq!(section["tip"], level["tip"], "{kind} level, {what}");
        assert_eq!(
            Value::Bool(section["muted"] == false),
            level["on"],
            "{kind} level, {what}"
        );
    }
    let got: Vec<Value> = view::devices(items, default)
        .iter()
        .map(|d| json!({"title": d["label"], "lead": d["glyph"], "check": d["check"]}))
        .collect();
    assert_eq!(Value::from(got), want["rows"], "{kind} rows, {what}");
}

fn check_apps(r: &Read, want: &Value, what: &str) {
    assert_eq!(Value::Bool(!r.streams.is_empty()), want["shown"], "{what}");
    let got: Vec<Value> = view::streams(&r.streams, &|_| Vec::new())
        .iter()
        .map(|a| json!({"id": a["node"], "title": a["title"], "value": a["value"], "tooltip": a["detail"]}))
        .collect();
    let want: Vec<Value> = want["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| json!({"id": a["id"], "title": a["title"], "value": a["value"], "tooltip": a["tooltip"]}))
        .collect();
    assert_eq!(got, want, "apps of {what}");
}

#[test]
fn endpoints_panel_and_bar_against_their_python() {
    let (mut scenarios, mut states, mut rows) = (0, 0, 0);
    for c in cases("scenario") {
        scenarios += 1;
        for st in c["states"].as_array().unwrap() {
            states += 1;
            let (inp, out) = (&st["in"], &st["out"]);
            let input = input(inp);
            let r = read(&input);
            let what = format!("{inp}");
            rows += check_endpoints(&r, out, &what);
            let state = view::state(&r, input.status);
            assert_eq!(state["missing"], out["missing"], "{what}");
            assert_eq!(state["bar"], out["bar"], "bar of {what}");
            check_section(&state, Kind::Sink, &r, &out["view"], &what);
            check_section(&state, Kind::Source, &r, &out["view"], &what);
            check_apps(&r, &out["view"]["apps"], &what);
        }
    }
    assert!(
        scenarios > 200 && states > 400 && rows > 1000,
        "{scenarios} {states} {rows}"
    );
}

#[test]
fn route_fields_as_wireplumber_names_them() {
    let route = Pod::Object {
        ty: 0x4_0002,
        id: 13,
        props: vec![
            (1, Pod::Int(4)),
            (2, Pod::Id(1)),
            (3, Pod::Int(2)),
            (5, Pod::Str("Speaker".into())),
            (7, Pod::Id(2)),
            (
                8,
                Pod::Struct(vec![
                    Pod::Int(1),
                    Pod::Str("port.type".into()),
                    Pod::Str("speaker".into()),
                ]),
            ),
            (9, Pod::Array(vec![Pod::Int(1)])),
            (
                10,
                Pod::Object {
                    ty: 0x4_0002,
                    id: 2,
                    props: vec![],
                },
            ),
        ],
    };
    let f = endpoints::route_fields(&route);
    assert_eq!(
        Value::Object(f),
        json!({"index": 4, "direction": 1, "device": 2, "description": "Speaker", "available": 2,
               "info": [1, "port.type", "speaker"], "profiles": null, "props": null})
    );
}

#[test]
fn cube_root_as_wireplumber_gives_it() {
    for (linear, want) in [
        (f64::from(0.2f32), 0.584_803_550_547_323_7_f64),
        (f64::from(0.6f32), 0.843_432_676_473_416_7),
        (0.571_790_754_795_074_5, 0.830_001_816_803_046_2),
    ] {
        assert_eq!(
            endpoints::cubic(linear).to_bits(),
            want.to_bits(),
            "{linear}"
        );
    }
    assert_eq!(endpoints::cubic(0.0).to_bits(), 0.0f64.to_bits());
    assert_eq!(endpoints::cubic(-1.0).to_bits(), 0.0f64.to_bits());
}
