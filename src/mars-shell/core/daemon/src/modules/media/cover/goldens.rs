use serde_json::{Value, json};

use super::accent::{accent_of, palette_of};
use super::decode::decoded;

const GOLDENS: &str = include_str!("../../../../../goldens/media_panel.jsonl");

fn bytes_of(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
        .collect()
}

const JPEG_CHANNEL_TOLERANCE: u8 = 8;

fn channels(hex: &str) -> Vec<u8> {
    bytes_of(hex.strip_prefix('#').unwrap())
}

fn assert_near(got: Option<&str>, wanted: &Value, name: &str) {
    let (got, wanted) = (channels(got.unwrap()), channels(wanted.as_str().unwrap()));
    let near = got
        .iter()
        .zip(&wanted)
        .all(|(a, b)| a.abs_diff(*b) <= JPEG_CHANNEL_TOLERANCE);
    assert!(near, "{name}: {got:?} against {wanted:?}");
}

#[test]
fn accents_against_their_python() {
    let mut checked = 0;
    for line in GOLDENS.lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        if case["case"] != "accent" {
            continue;
        }
        let name = case["name"].as_str().unwrap();
        let image = decoded(&bytes_of(case["image"].as_str().unwrap())).unwrap();
        assert_eq!(json!([image.width, image.height]), case["size"], "{name}");
        let palette: Vec<Value> = palette_of(&image)
            .iter()
            .map(|c| json!([c.count, c.colour]))
            .collect();
        let accent = accent_of(&image);
        if name.contains("jpeg") {
            assert_near(accent.dark.as_deref(), &case["dark"], name);
            assert_near(accent.light.as_deref(), &case["light"], name);
        } else {
            assert_eq!(Value::from(palette), case["palette"], "{name}");
            assert_eq!(
                json!([accent.dark, accent.light]),
                json!([case["dark"], case["light"]]),
                "{name}"
            );
        }
        checked += 1;
    }
    assert_eq!(checked, 32);
}
