use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use serde_json::Value;
use serde_json::json;

use super::monitor::Monitor;
use crate::modules::bar::Numbering;
use crate::util::py;

#[must_use]
pub(super) fn workspaces(answer: &Value) -> Vec<Value> {
    let mut rows: Vec<(i64, Value)> = answer
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|w| {
            let num = py::int_of(Some(w.get("id")?));
            Some((
                num,
                json!({
                    "id": num.to_string(),
                    "num": num,
                    "name": w.get("name").and_then(Value::as_str).unwrap_or(""),
                    "monitor": w.get("monitor").and_then(Value::as_str).unwrap_or(""),
                    "windows": py::int_of(w.get("windows")),
                }),
            ))
        })
        .collect();
    rows.sort_by_key(|(num, _)| *num);
    rows.into_iter().map(|(_, r)| r).collect()
}

#[must_use]
pub(super) fn monitors(answer: &Value) -> Vec<Value> {
    Monitor::all(answer)
        .iter()
        .map(|monitor| {
            let logical = monitor.logical_size();
            json!({
                "id": monitor.name,
                "focused": monitor.focused,
                "x": monitor.x,
                "y": monitor.y,
                "width": monitor.pixel_width,
                "height": monitor.pixel_height,
                "transform": monitor.transform,
                "scale": monitor.scale,
                "logical_width": logical.width,
                "logical_height": logical.height,
                "active_ws": monitor.active_workspace,
            })
        })
        .collect()
}

#[must_use]
pub(super) fn active(window: &Value, props: Option<&Value>) -> Value {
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
        "fullscreen": py::int_of(window.get("fullscreen")),
        "pid": window.get("pid").and_then(Value::as_u64),
        "opaque": props.and_then(|p| p.get("opaque")).and_then(Value::as_bool).unwrap_or(false),
    })
}

const OTHER_LABEL: &str = "\u{ea71}";
const NUMBERED: RangeInclusive<i64> = 1..=10;
const DIGITS: i64 = 10;
pub(super) const PERSISTENT: RangeInclusive<i64> = 1..=5;

#[must_use]
pub(super) fn label(num: i64, numbering: Numbering) -> String {
    match numbering {
        _ if !NUMBERED.contains(&num) => OTHER_LABEL.into(),
        Numbering::FromZero { zero_label } if num == 1 => zero_label.into(),
        Numbering::FromZero { .. } => (num - 1).to_string(),
        Numbering::FromOne => num.to_string(),
    }
}

#[must_use]
pub(super) fn key(num: i64, numbering: Numbering) -> Option<String> {
    if !NUMBERED.contains(&num) {
        return None;
    }
    let digit = match numbering {
        Numbering::FromZero { .. } => num - 1,
        Numbering::FromOne => num % DIGITS,
    };
    Some(digit.to_string())
}

#[must_use]
pub(super) fn bar(
    connector: &str,
    workspaces: &Value,
    monitors: &Value,
    numbering: Numbering,
) -> Option<Vec<Value>> {
    let monitor = monitors
        .as_array()?
        .iter()
        .find(|m| m.get("name").and_then(Value::as_str) == Some(connector))?;
    let active = py::int_of(monitor.pointer("/activeWorkspace/id"));
    let all: Vec<&Value> = workspaces
        .as_array()
        .into_iter()
        .flatten()
        .filter(|w| w.get("id").is_some())
        .collect();
    let id = |w: &Value| py::int_of(w.get("id"));
    let on = |w: &Value| w.get("monitor").and_then(Value::as_str) == Some(connector);
    let here: BTreeMap<i64, i64> = all
        .iter()
        .filter(|w| on(w) && id(w) > 0)
        .map(|w| (id(w), py::int_of(w.get("windows"))))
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
                json!({"id": n.to_string(), "num": n, "label": label(n, numbering), "active": n == active,
                       "empty": here.get(&n).copied().unwrap_or(0) == 0})
            })
            .collect(),
    )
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
    fn monitors_carry_pixels_and_the_rotated_scaled_logical_size() {
        let rows = monitors(&json!([
            {"name": "DP-1", "focused": true, "x": -1440, "y": 0, "width": 3840,
             "height": 2160, "scale": 1.5, "transform": 3, "activeWorkspace": {"id": 4}},
        ]));
        let row = &rows[0];
        assert_eq!(row["id"], "DP-1");
        assert_eq!(
            (row["width"].as_i64(), row["height"].as_i64()),
            (Some(3840), Some(2160))
        );
        assert_eq!(row["transform"], 3);
        assert_eq!(row["logical_width"], 1440);
        assert_eq!(row["logical_height"], 2560);
        assert_eq!(row["active_ws"], 4);
    }

    #[test]
    fn numbered_from_zero_the_first_shows_its_icon_and_the_keys_are_one_less() {
        let numbering = Numbering::FromZero {
            zero_label: "\u{f427}",
        };
        let labels: Vec<String> = (1..=11).map(|num| label(num, numbering)).collect();
        assert_eq!(
            labels,
            [
                "\u{f427}", "1", "2", "3", "4", "5", "6", "7", "8", "9", "\u{ea71}"
            ]
        );
        let keys: Vec<Option<String>> = [1, 2, 10, 11].map(|num| key(num, numbering)).into();
        assert_eq!(
            keys,
            [Some("0".into()), Some("1".into()), Some("9".into()), None]
        );
    }

    #[test]
    fn numbered_from_one_ten_is_on_the_zero_key() {
        let labels: Vec<String> = [1, 9, 10, 11, 0]
            .map(|num| label(num, Numbering::FromOne))
            .into();
        assert_eq!(labels, ["1", "9", "10", "\u{ea71}", "\u{ea71}"]);
        let keys: Vec<Option<String>> = [1, 9, 10, 11]
            .map(|num| key(num, Numbering::FromOne))
            .into();
        assert_eq!(
            keys,
            [Some("1".into()), Some("9".into()), Some("0".into()), None]
        );
    }

    #[test]
    fn a_label_and_its_key_agree_whatever_the_numbering() {
        for numbering in [Numbering::FromZero { zero_label: "0" }, Numbering::FromOne] {
            for num in NUMBERED {
                let shown = label(num, numbering);
                let typed = key(num, numbering).unwrap();
                assert!(shown.ends_with(&typed), "{num} {numbering:?}");
            }
        }
    }

    #[test]
    fn no_active_window_is_null() {
        let row = active(&json!({}), None);
        assert_eq!(row["window"], Value::Null);
        assert_eq!(row["pid"], Value::Null);
        assert_eq!(row["opaque"], false);
    }

    #[test]
    fn active_window_carries_its_opaque_prop() {
        let window = json!({"address": "0x1", "pid": 7});
        for opaque in [true, false] {
            let props = json!({ "opaque": opaque });
            assert_eq!(active(&window, Some(&props))["opaque"], opaque);
        }
    }
}
