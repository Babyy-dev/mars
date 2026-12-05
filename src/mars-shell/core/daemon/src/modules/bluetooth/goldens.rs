use serde_json::{Value, json};

use super::view;
use crate::util::charge::Levels;
use crate::util::objmgr::Objects;

const GOLDENS: &str = include_str!("../../../../goldens/bluetooth.jsonl");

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

fn row(r: &Value) -> Value {
    json!({"row": {"title": r["name"], "lead": r["glyph"], "sub": r["sub"], "lock": false,
                   "tooltip": null, "info": r["info"], "on": r["connected"]}})
}

#[test]
fn battery_and_icons() {
    let mut n = 0;
    for line in GOLDENS.lines() {
        let c: Value = serde_json::from_str(line).unwrap();
        match c["case"].as_str().unwrap() {
            "battery" => {}
            "icon" => {
                let mut objs = Objects::new();
                let mut d = serde_json::Map::new();
                d.insert("Adapter".into(), "/a".into());
                d.insert("Paired".into(), true.into());
                d.insert("Name".into(), "x".into());
                if let Some(i) = c["icon"].as_str() {
                    d.insert("Icon".into(), i.into());
                }
                objs.insert(
                    "/a".into(),
                    [(
                        view::ADAPTER.to_string(),
                        json!({"Powered": true}).as_object().unwrap().clone(),
                    )]
                    .into(),
                );
                objs.insert("/a/d".into(), [(view::DEVICE.to_string(), d)].into());
                let (_, rows) = view::main(
                    &view::read(Some(&objs)),
                    &mut view::Order::default(),
                    Levels::default().warn_at,
                );
                assert_eq!(
                    (&rows[0]["kind"], &rows[0]["glyph"]),
                    (&c["kind"], &c["glyph"]),
                    "{c}"
                );
            }
            _ => continue,
        }
        n += 1;
    }
    assert_eq!(n, 19);
}

fn main_as_drawn(main: &Value, rows: &[Value]) -> Value {
    let mut drawn = json!({
        "glyph": main["glyph"], "on": main["on"], "sub": main["sub"], "switch": main["switch"],
        "switchable": main["switchable"], "empty": !main["unavailable"].is_null(), "why": main["unavailable"],
        "lists": main["on"], "discovering": main["discovering"],
    });
    if main["on"] != true {
        return drawn;
    }
    let group = |name: &str| -> Vec<Value> {
        rows.iter()
            .filter(|r| r["group"] == name)
            .map(row)
            .collect()
    };
    drawn["mine_head"] = main["mine"].clone();
    drawn["mine"] = Value::Array(group("mine"));
    let mut others = group("others");
    if !main["others_empty"].is_null() {
        others.push(json!({"label": main["others_empty"]}));
    }
    drawn["others"] = Value::Array(others);
    drawn
}

fn without_battery_text(shown: &Value) -> Value {
    let mut shown = shown.clone();
    for list in ["mine", "others"] {
        for item in shown
            .get_mut(list)
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            if let Some(row) = item.get_mut("row").and_then(Value::as_object_mut) {
                row.remove("value");
                row.remove("value_tooltip");
            }
        }
    }
    shown
}

fn details_by_path(pages: &[Value]) -> Vec<Value> {
    let mut pages = pages.to_vec();
    pages.sort_by_key(|v| v["path"].as_str().unwrap().to_string());
    pages
}

#[test]
fn panel_and_bar_against_their_python() {
    let mut checked = 0;
    for line in GOLDENS.lines() {
        let c: Value = serde_json::from_str(line).unwrap();
        if c["case"] != "scenario" {
            continue;
        }
        let mut order = view::Order::default();
        for st in c["states"].as_array().unwrap() {
            let objs = objects(&st["objects"]);
            let (main, rows) = view::main(
                &view::read(objs.as_ref()),
                &mut order,
                Levels::default().warn_at,
            );
            let what = st["objects"].to_string();
            assert_eq!(
                main_as_drawn(&main, &rows),
                without_battery_text(&st["view"]["main"]),
                "main, {what}"
            );
            let details: Vec<Value> = rows
                .iter()
                .filter(|r| r["paired"] == true)
                .map(|r| json!({"path": r["id"], "kind": r["kind"], "address": r["address"], "battery": r["battery"].as_i64().map(|b| format!("{b}%"))}))
                .collect();
            assert_eq!(
                details_by_path(&details),
                details_by_path(st["view"]["details"].as_array().unwrap()),
                "details, {what}"
            );
            let b = view::bar(objs.as_ref());
            assert_eq!(
                json!({"kind": b["kind"], "devices": b["devices"], "glyph": b["glyph"], "tip": b["tooltip"]}),
                st["bar"],
                "bar, {what}"
            );
            checked += 1;
        }
    }
    assert!(checked > 100, "{checked}");
}
