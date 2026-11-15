use std::collections::{BTreeMap, HashMap};

use serde_json::{Map, Value, json};

use super::view;
use crate::util::objmgr::Objects;

const GOLDENS: &str = include_str!("../../../../goldens/wifi.jsonl");

fn objects(v: &Value) -> Option<Objects> {
    let o = v.as_object()?;
    Some(
        o.iter()
            .map(|(p, i)| {
                (
                    p.clone(),
                    i.as_object()
                        .unwrap()
                        .iter()
                        .map(|(n, m)| (n.clone(), m.as_object().unwrap().clone()))
                        .collect(),
                )
            })
            .collect(),
    )
}

#[derive(Default)]
struct StandInRow {
    title: Value,
    lead: Value,
    sub: Value,
    lock: bool,
    tooltip: Value,
}

impl StandInRow {
    fn remembered(&self) -> Value {
        json!({"title": self.title, "lead": self.lead, "sub": self.sub, "value": null, "lock": self.lock,
               "tooltip": self.tooltip, "value_tooltip": null, "info": false, "on": false})
    }
}

fn count(v: &Value) -> usize {
    usize::try_from(v.as_u64().unwrap()).unwrap()
}

#[test]
fn formatters() {
    let mut n = 0;
    for line in GOLDENS.lines() {
        let c: Value = serde_json::from_str(line).unwrap();
        match c["case"].as_str().unwrap() {
            "duration" => assert_eq!(view::duration(c["s"].as_i64().unwrap()), c["out"], "{c}"),
            "rate" => assert_eq!(view::rate(c["units"].as_i64()), c["out"], "{c}"),
            "bars" => {
                let d = c["dbm"].as_f64();
                assert_eq!(view::bars(d), count(&c["bars"]), "{c}");
                if d.is_some() {
                    assert_eq!(view::quality(d), c["quality"], "{c}");
                }
            }
            "band" => assert_eq!(view::band(c["mhz"].as_i64().unwrap()), c["out"], "{c}"),
            "security" => assert_eq!(view::security(c["kind"].as_str().unwrap()), c["out"], "{c}"),
            "ago" => assert_eq!(
                view::ago(c["iso"].as_str(), c["now"].as_f64().unwrap()),
                c["out"],
                "{c}"
            ),
            "hotspot" => assert_eq!(
                view::hotspot_summary(c["hs"].as_object().unwrap(), count(&c["clients"])),
                c["out"],
                "{c}"
            ),
            _ => continue,
        }
        n += 1;
    }
    assert!(n > 70, "{n}");
}

struct Scenario<'s> {
    read: view::Read,
    diag: Option<Map<String, Value>>,
    info: Map<String, Value>,
    now: f64,
    state: &'s Value,
    what: String,
}

fn check_main(sc: &Scenario, order: &mut view::Order) {
    let st = sc.state;
    let summary = view::hotspot_summary(st["hs"].as_object().unwrap(), count(&st["clients"]));
    let (main, rows) = view::main(&sc.read, sc.diag.as_ref(), &summary, order);
    let mut got = json!({
        "glyph": main["glyph"], "on": main["on"], "sub": main["sub"], "switch": main["switch"],
        "switchable": main["switchable"],
        "current": main["current"].as_object().map(|c| json!({"title": c["name"], "lead": c["glyph"], "sub": c["sub"]})),
        "lists": main["lists"], "more": main["more"], "scanning": main["scanning"], "saved": main["saved"], "hotspot": main["hotspot"],
    });
    if main["lists"] == true {
        got["list_title"] = main["list_title"].clone();
        got["list"] = Value::Array(list_as_drawn(&main, &rows));
    }
    assert_eq!(got, st["view"]["main"], "main, {}", sc.what);
}

fn list_as_drawn(main: &Value, rows: &[Value]) -> Vec<Value> {
    let mut list = Vec::new();
    let known_any = rows.iter().any(|r| r["group"] == "known");
    let mut said_other = false;
    for r in rows {
        if r["group"] == "other" && known_any && !said_other {
            list.push(json!({"label": "Other Networks"}));
            said_other = true;
        }
        let drawn = StandInRow {
            title: r["name"].clone(),
            lead: r["glyph"].clone(),
            sub: r["sub"].clone(),
            lock: r["lock"] == true,
            tooltip: r["tooltip"].clone(),
        };
        list.push(json!({"row": drawn.remembered()}));
    }
    if !main["list_empty"].is_null() {
        list.push(json!({"label": main["list_empty"]}));
    }
    list
}

fn check_details(sc: &Scenario, link: &Value, saved: &[Value]) {
    let s = &sc.read;
    for want in sc.state["view"]["details"].as_array().unwrap() {
        let path = want["path"].as_str().unwrap();
        let k = s.known.iter().find(|k| k.path == path);
        let net = s.networks.iter().find(|n| {
            n.path == path || k.is_some_and(|k| n.known.as_deref() == Some(k.path.as_str()))
        });
        if k.is_none() && net.is_none() {
            assert_eq!(want["gone"], true, "{}", sc.what);
            continue;
        }
        let joined = net.is_some_and(|n| Some(&n.path) == s.connected.as_ref())
            && view::joined_states(&s.state);
        let mut d = Map::new();
        if joined {
            for key in [
                "signal", "band", "speed", "security", "time", "bssid", "ip4", "ip6", "router",
                "dns",
            ] {
                if let Some(v) = link.get(key) {
                    d.insert(key.into(), v.clone());
                }
            }
        }
        let sv = k.and_then(|k| saved.iter().find(|r| r["id"] == k.path.as_str()));
        if let Some(r) = sv {
            d.insert("kind".into(), r["kind"].clone());
            d.insert("last".into(), r["last"].clone());
        }
        d.insert("joined".into(), joined.into());
        d.insert(
            "vis".into(),
            json!({"ip6": !joined || link["ip6_shown"] == true, "kind": k.is_none() || !joined, "last": k.is_none() || !joined,
                   "join": net.is_some() && !joined, "disconnect": joined, "forget": k.is_some()}),
        );
        d.insert("known".into(), k.is_some().into());
        d.insert("auto".into(), sv.map_or(Value::Null, |r| r["auto"].clone()));
        let mut want = want.clone();
        want.as_object_mut().unwrap().remove("path");
        assert_eq!(Value::Object(d), want, "details {path}, {}", sc.what);
    }
}

fn check_saved(sc: &Scenario, saved: &[Value]) {
    let got: Vec<Value> = if saved.is_empty() {
        let none_yet = StandInRow {
            title: "None yet".into(),
            ..StandInRow::default()
        };
        vec![none_yet.remembered()]
    } else {
        saved
            .iter()
            .map(|r| {
                StandInRow {
                    title: r["name"].clone(),
                    sub: r["sub"].clone(),
                    ..StandInRow::default()
                }
                .remembered()
            })
            .collect()
    };
    assert_eq!(
        Value::Array(got),
        sc.state["view"]["saved"],
        "saved, {}",
        sc.what
    );
}

fn check_bar(sc: &Scenario, objs: Option<&Objects>) {
    let st = sc.state;
    let hotspot_on = st["hs_file"].get("state").and_then(Value::as_str) == Some("on");
    let b = view::bar(objs, hotspot_on, &HashMap::new());
    let got = json!({"kind": b["kind"], "name": b["name"], "bars": b["bars"], "hotspot": b["hotspot"], "glyph": b["glyph"], "tip": b["tooltip"]});
    assert_eq!(got, st["bar"], "bar, {}", sc.what);
}

#[test]
fn panel_and_bar_against_their_python() {
    let mut checked = 0;
    for line in GOLDENS.lines() {
        let c: Value = serde_json::from_str(line).unwrap();
        if c["case"] != "scenario" {
            continue;
        }
        let now = c["now"].as_f64().unwrap();
        let mut order = view::Order::default();
        for st in c["states"].as_array().unwrap() {
            let objs = objects(&st["objects"]);
            let signals: BTreeMap<String, f64> = st["signals"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), v.as_f64().unwrap()))
                .collect();
            let sc = Scenario {
                read: view::read(objs.as_ref(), &signals),
                diag: st["diag"].as_object().cloned(),
                info: st["info"].as_object().cloned().unwrap_or_default(),
                now,
                state: st,
                what: st["objects"].to_string(),
            };
            check_main(&sc, &mut order);
            let link = view::link(&sc.read, sc.diag.as_ref(), &sc.info);
            let saved = view::saved(&sc.read, sc.now);
            check_details(&sc, &link, &saved);
            check_saved(&sc, &saved);
            check_bar(&sc, objs.as_ref());
            checked += 1;
        }
    }
    assert!(checked > 100, "{checked}");
}
