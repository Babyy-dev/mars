use serde_json::Value;
use serde_json::json;

use super::rows::bar;
use crate::modules::bar::Numbering;

const GOLDENS: &str = include_str!("../../../../goldens/bar.jsonl");

#[test]
fn the_bars_python_goldens_hold() {
    let mut checked = 0;
    for line in GOLDENS.lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        for (connector, want) in case["bars"].as_object().unwrap() {
            let rows = bar(
                connector,
                &case["workspaces"],
                &case["monitors"],
                Numbering::default(),
            )
            .expect("Python drew this bar");
            let slots: Vec<Value> = rows
                .iter()
                .map(|r| json!([r["num"], r["label"], r["empty"]]))
                .collect();
            let active = rows
                .iter()
                .find(|r| r["active"] == true)
                .map_or(Value::Null, |r| r["num"].clone());
            assert_eq!(
                (json!(slots), active),
                (want["slots"].clone(), want["active"].clone()),
                "{connector} in {line}"
            );
            checked += 1;
        }
        assert!(
            bar(
                "DP-9",
                &case["workspaces"],
                &case["monitors"],
                Numbering::default()
            )
            .is_none(),
            "no such monitor: no bar"
        );
    }
    assert!(checked > 400, "{checked}");
}
