use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::io;

use serde_json::Value;
use serde_json::json;

use super::rows::PERSISTENT;
use super::rows::label;
use super::socket::query;
use crate::modules::theme::theme_dir;

const NEW_LABEL: &str = "+";
const UNFOCUSED_AGE: i64 = 99;

pub(super) struct Answers {
    pub monitors: Value,
    pub workspaces: Value,
    pub clients: Value,
    pub rounding: i64,
}

pub(super) async fn read(monitor: Option<&str>) -> io::Result<Option<Value>> {
    let (monitors, workspaces, clients, rounding) = tokio::join!(
        query("monitors"),
        query("workspaces"),
        query("clients"),
        query("getoption decoration:rounding"),
    );
    let answers = Answers {
        monitors: monitors?,
        workspaces: workspaces?,
        clients: clients?,
        rounding: rounding
            .ok()
            .and_then(|r| r.get("int").and_then(Value::as_i64))
            .unwrap_or(0),
    };
    let wallpaper = theme_dir().join("wallpaper");
    Ok(model(&answers, monitor).map(|mut m| {
        m["wallpaper"] = json!(wallpaper.to_string_lossy());
        m
    }))
}

fn chosen_monitor<'a>(monitors: &'a [Value], wanted: Option<&str>) -> Option<&'a Value> {
    match wanted {
        Some(name) => monitors.iter().find(|m| m["name"].as_str() == Some(name)),
        None => monitors
            .iter()
            .find(|m| m["focused"].as_bool() == Some(true))
            .or_else(|| monitors.first()),
    }
}

#[must_use]
pub(super) fn model(answers: &Answers, wanted: Option<&str>) -> Option<Value> {
    let monitors = answers.monitors.as_array()?;
    let monitor = chosen_monitor(monitors, wanted)?;
    let name = monitor["name"].as_str()?;
    let scale = monitor["scale"]
        .as_f64()
        .filter(|s| *s > 0.0)
        .unwrap_or(1.0);
    let pixel_width = number(&monitor["width"]);
    let pixel_height = number(&monitor["height"]);
    let (width, height) = if monitor["transform"].as_i64().unwrap_or(0) % 2 == 1 {
        (pixel_height / scale, pixel_width / scale)
    } else {
        (pixel_width / scale, pixel_height / scale)
    };
    let origin = (number(&monitor["x"]), number(&monitor["y"]));
    let active = monitor
        .pointer("/activeWorkspace/id")
        .and_then(Value::as_i64)?;
    let mut spaces = workspace_ids(&answers.workspaces, name, active);
    place_windows(&mut spaces, &answers.clients, origin);
    let new_num = spaces.keys().next_back().copied().unwrap_or(0) + 1;
    let mut rows: Vec<Value> = spaces
        .into_iter()
        .map(|(num, windows)| json!({"num": num, "label": label(num), "new": false, "windows": windows}))
        .collect();
    rows.push(json!({"num": new_num, "label": NEW_LABEL, "new": true, "windows": []}));
    Some(json!({
        "monitor": name,
        "width": width,
        "height": height,
        "pixel_width": pixel_width,
        "reserved": monitor.get("reserved").cloned().unwrap_or_else(|| json!([0, 0, 0, 0])),
        "active": active,
        "rounding": answers.rounding,
        "workspaces": rows,
    }))
}

fn workspace_ids(workspaces: &Value, monitor: &str, active: i64) -> BTreeMap<i64, Vec<Value>> {
    let all: Vec<(i64, bool)> = workspaces
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|w| {
            let num = w["id"].as_i64().filter(|n| *n > 0)?;
            Some((num, w["monitor"].as_str() == Some(monitor)))
        })
        .collect();
    let elsewhere: BTreeSet<i64> = all
        .iter()
        .filter(|(_, here)| !here)
        .map(|(n, _)| *n)
        .collect();
    let mut ids: BTreeSet<i64> = all
        .iter()
        .filter(|(_, here)| *here)
        .map(|(n, _)| *n)
        .collect();
    ids.extend(PERSISTENT.filter(|n| !elsewhere.contains(n)));
    ids.insert(active);
    ids.into_iter().map(|n| (n, Vec::new())).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Stacking {
    fullscreen: bool,
    floating: bool,
    recency: i64,
}

fn place_windows(spaces: &mut BTreeMap<i64, Vec<Value>>, clients: &Value, origin: (f64, f64)) {
    let mut placed: BTreeMap<i64, Vec<(Value, Stacking)>> = BTreeMap::new();
    for client in clients.as_array().into_iter().flatten() {
        let Some(num) = client.pointer("/workspace/id").and_then(Value::as_i64) else {
            continue;
        };
        let shown =
            client["mapped"].as_bool().unwrap_or(true) && client["hidden"].as_bool() != Some(true);
        if !spaces.contains_key(&num) || !shown {
            continue;
        }
        let floating = client["floating"].as_bool().unwrap_or(false);
        let fullscreen = client["fullscreen"].as_i64().unwrap_or(0) != 0
            || client["fullscreen"].as_bool() == Some(true);
        let age = client["focusHistoryID"].as_i64().unwrap_or(UNFOCUSED_AGE);
        let window = json!({
            "address": client["address"].as_str().unwrap_or(""),
            "stable_id": stable_id(&client["stableId"]),
            "title": client["title"].as_str().unwrap_or(""),
            "class": client["class"].as_str().unwrap_or(""),
            "x": number(&client["at"][0]) - origin.0,
            "y": number(&client["at"][1]) - origin.1,
            "w": number(&client["size"][0]),
            "h": number(&client["size"][1]),
            "floating": floating,
            "fullscreen": fullscreen,
        });
        placed.entry(num).or_default().push((
            window,
            Stacking {
                fullscreen,
                floating,
                recency: -age,
            },
        ));
    }
    for (num, mut windows) in placed {
        windows.sort_by_key(|(_, order)| *order);
        if let Some(space) = spaces.get_mut(&num) {
            space.extend(windows.into_iter().map(|(w, _)| w));
        }
    }
}

fn stable_id(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answers() -> Answers {
        Answers {
            monitors: json!([
                {"name": "HDMI-A-1", "focused": false, "x": 0, "y": 0, "width": 1920,
                 "height": 1080, "scale": 1.0, "transform": 0, "reserved": [0, 0, 0, 0],
                 "activeWorkspace": {"id": 3}},
                {"name": "eDP-1", "focused": true, "x": 1920, "y": 0, "width": 2880,
                 "height": 1800, "scale": 1.6, "transform": 0, "reserved": [0, 30, 0, 0],
                 "activeWorkspace": {"id": 7}},
            ]),
            workspaces: json!([
                {"id": 3, "monitor": "HDMI-A-1"},
                {"id": 7, "monitor": "eDP-1"},
                {"id": 2, "monitor": "eDP-1"},
                {"id": -98, "monitor": "eDP-1"},
            ]),
            clients: json!([
                {"address": "0xa", "stableId": "1f", "title": "t", "class": "old", "workspace": {"id": 7},
                 "at": [1930, 40], "size": [800, 600], "floating": false, "fullscreen": 0,
                 "focusHistoryID": 2, "mapped": true, "hidden": false},
                {"address": "0xb", "stableId": "20", "title": "t", "class": "float", "workspace": {"id": 7},
                 "at": [2000, 100], "size": [300, 200], "floating": true, "fullscreen": 0,
                 "focusHistoryID": 3, "mapped": true, "hidden": false},
                {"address": "0xc", "stableId": "21", "title": "t", "class": "new", "workspace": {"id": 7},
                 "at": [2730, 40], "size": [800, 600], "floating": false, "fullscreen": 0,
                 "focusHistoryID": 0, "mapped": true, "hidden": false},
                {"address": "0xd", "stableId": "22", "title": "t", "class": "tab", "workspace": {"id": 7},
                 "at": [2730, 40], "size": [800, 600], "floating": false, "fullscreen": 0,
                 "focusHistoryID": 1, "mapped": true, "hidden": true},
                {"address": "0xe", "stableId": "23", "title": "t", "class": "there", "workspace": {"id": 3},
                 "at": [0, 0], "size": [800, 600], "floating": false, "fullscreen": 0,
                 "focusHistoryID": 4, "mapped": true, "hidden": false},
            ]),
            rounding: 5,
        }
    }

    #[test]
    fn focused_monitor_with_persistent_slots_and_a_new_card() {
        let m = model(&answers(), None).unwrap();
        let nums: Vec<i64> = m["workspaces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["num"].as_i64().unwrap())
            .collect();
        assert_eq!(nums, vec![1, 2, 4, 5, 7, 8]);
        assert_eq!(m["workspaces"][5]["new"], json!(true));
        assert_eq!(m["workspaces"][0]["label"], json!("\u{f405}"));
        assert_eq!(m["width"], json!(1800.0));
        assert_eq!(m["active"], json!(7));
    }

    #[test]
    fn windows_tiled_before_floating_older_first_relative_to_the_monitor() {
        let m = model(&answers(), None).unwrap();
        let seven = &m["workspaces"][4]["windows"];
        let classes: Vec<&str> = seven
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["class"].as_str().unwrap())
            .collect();
        assert_eq!(classes, vec!["old", "new", "float"]);
        assert_eq!(seven[0]["x"], json!(10.0));
        assert_eq!(seven[0]["stable_id"], json!("1f"));
    }

    #[test]
    fn a_named_monitor_is_shown_instead_of_the_focused_one() {
        let m = model(&answers(), Some("HDMI-A-1")).unwrap();
        assert_eq!(m["active"], json!(3));
        assert!(model(&answers(), Some("DP-9")).is_none());
    }
}
