use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use serde_json::Value;
use serde_json::json;

#[must_use]
pub(super) fn workspaces(answer: &Value) -> Vec<Value> {
    let mut rows: Vec<(i64, Value)> = answer
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|w| {
            let num = w.get("id")?.as_i64()?;
            Some((
                num,
                json!({
                    "id": num.to_string(),
                    "num": num,
                    "name": w.get("name").and_then(Value::as_str).unwrap_or(""),
                    "monitor": w.get("monitor").and_then(Value::as_str).unwrap_or(""),
                    "windows": w.get("windows").and_then(Value::as_i64).unwrap_or(0),
                }),
            ))
        })
        .collect();
    rows.sort_by_key(|(num, _)| *num);
    rows.into_iter().map(|(_, r)| r).collect()
}

#[must_use]
pub(super) fn monitors(answer: &Value) -> Vec<Value> {
    answer
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            Some(json!({
                "id": m.get("name")?.as_str()?,
                "focused": m.get("focused").and_then(Value::as_bool).unwrap_or(false),
                "x": int(m, "x"),
                "y": int(m, "y"),
                "width": int(m, "width"),
                "height": int(m, "height"),
                "scale": m.get("scale").and_then(Value::as_f64).unwrap_or(1.0),
                "active_ws": m.pointer("/activeWorkspace/id").and_then(Value::as_i64),
            }))
        })
        .collect()
}

#[must_use]
pub(super) fn active(window: &Value) -> Value {
    let text = |key: &str| {
        window
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let address = window
        .get("address")
        .and_then(Value::as_str)
        .filter(|a| !a.is_empty());
    json!({
        "window": address,
        "class": text("class"),
        "title": text("title"),
        "fullscreen": window.get("fullscreen").and_then(Value::as_i64).unwrap_or(0),
        "pid": window.get("pid").and_then(Value::as_u64),
    })
}

const HOME_LABEL: &str = "\u{f405}";
const OTHER_LABEL: &str = "\u{ea71}";
pub(super) const PERSISTENT: RangeInclusive<i64> = 1..=5;

pub(super) fn label(num: i64) -> String {
    match num {
        1 => HOME_LABEL.into(),
        2..=10 => (num - 1).to_string(),
        _ => OTHER_LABEL.into(),
    }
}

#[must_use]
pub(super) fn bar(connector: &str, workspaces: &Value, monitors: &Value) -> Option<Vec<Value>> {
    let monitor = monitors
        .as_array()?
        .iter()
        .find(|m| m.get("name").and_then(Value::as_str) == Some(connector))?;
    let active = monitor
        .pointer("/activeWorkspace/id")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let all: Vec<&Value> = workspaces
        .as_array()
        .into_iter()
        .flatten()
        .filter(|w| w.get("id").is_some())
        .collect();
    let id = |w: &Value| w.get("id").and_then(Value::as_i64).unwrap_or(0);
    let on = |w: &Value| w.get("monitor").and_then(Value::as_str) == Some(connector);
    let here: BTreeMap<i64, i64> = all
        .iter()
        .filter(|w| on(w) && id(w) > 0)
        .map(|w| (id(w), w.get("windows").and_then(Value::as_i64).unwrap_or(0)))
        .collect();
    let elsewhere: BTreeSet<i64> = all.iter().filter(|w| !on(w)).map(|w| id(w)).collect();
    let mut ids: BTreeSet<i64> = here.keys().copied().collect();
    ids.extend(PERSISTENT.filter(|n| !elsewhere.contains(n)));
    if active > 0 {
        ids.insert(active);
    }
    Some(
        ids.into_iter()
            .map(|n| {
                json!({"id": n.to_string(), "num": n, "label": label(n), "active": n == active,
                       "empty": here.get(&n).copied().unwrap_or(0) == 0})
            })
            .collect(),
    )
}

fn int(value: &Value, key: &str) -> i64 {
    value.get(key).and_then(Value::as_i64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspaces_sorted_and_idless_skipped() {
        let j = json!([
            {"id": 3, "name": "3", "monitor": "eDP-1", "windows": 2},
            {"name": "special:x", "monitor": "eDP-1", "windows": 0},
            {"id": -98, "name": "special:magic", "monitor": "eDP-1", "windows": 1},
            {"id": 1, "name": "1", "monitor": "eDP-1", "windows": 0},
        ]);
        let ids: Vec<i64> = workspaces(&j)
            .iter()
            .map(|r| r["num"].as_i64().unwrap())
            .collect();
        assert_eq!(ids, vec![-98, 1, 3]);
    }

    #[test]
    fn no_active_window_is_null() {
        assert_eq!(active(&json!({}))["window"], Value::Null);
        assert_eq!(active(&json!({}))["pid"], Value::Null);
    }
}
