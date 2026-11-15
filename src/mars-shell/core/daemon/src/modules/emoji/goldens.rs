use std::collections::BTreeMap;
use std::collections::HashSet;
use std::fmt::Write;

use serde_json::Value;
use serde_json::json;

use super::data;
use super::data::Asked;
use super::data::Data;
use super::data::Kitchen;
use super::data::State;
use super::query;
use super::stickers;

const GOLDENS: &str = include_str!("../../../../goldens/emoji.jsonl");
const PLACE_GOLDENS: &str = include_str!("../../../../goldens/emoji_place.jsonl");
const EMOJI_TSV: &str = include_str!("../../../../../../../mars/.local/share/mars/data/emoji.tsv");
const KAOMOJI_TSV: &str =
    include_str!("../../../../../../../mars/.local/share/mars/data/kaomoji.tsv");
const NOW: f64 = 1_794_700_000.0;

fn loaded() -> Data {
    Data::new(data::load_emoji(EMOJI_TSV), data::load_kaomoji(KAOMOJI_TSV))
}

fn state_of(saved: &Value) -> State {
    let stamps = |stamps: &Value| -> Vec<f64> {
        stamps
            .as_array()
            .unwrap()
            .iter()
            .map(|stamp| stamp.as_f64().unwrap())
            .collect()
    };
    State {
        uses: saved["uses"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(base, used)| (base.clone(), stamps(used)))
            .collect(),
        tones: saved["tones"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(base, tone)| (base.clone(), tone.as_i64().unwrap()))
            .collect(),
    }
}

fn state_json(state: &State) -> Value {
    json!({"uses": state.uses, "tones": state.tones})
}

fn check_score(data: &Data, case: &Value) {
    let emoji = &data.emoji[data.by_base[case["emoji"].as_str().unwrap()]];
    let terms: Vec<String> = serde_json::from_value(case["terms"].clone()).unwrap();
    assert_eq!(json!(data::score(emoji, &terms)), case["out"], "{case}");
}

fn check_frecency(case: &Value) {
    let stamps: Vec<f64> = serde_json::from_value(case["stamps"].clone()).unwrap();
    let got = data::frecency(&stamps, case["now"].as_f64().unwrap());
    let want = case["out"].as_f64().unwrap();
    assert_eq!(got.to_bits(), want.to_bits(), "{case}");
}

fn check_state(case: &Value) {
    let python_raised = case["out"].get("raised").is_some();
    if python_raised {
        return;
    }
    let got = data::load_state(case["raw"].as_str().unwrap(), case["now"].as_f64().unwrap());
    assert_eq!(state_json(&got), case["out"], "{case}");
}

fn kitchen_of(case: &Value) -> Option<Kitchen> {
    case["kitchen"].as_object().map(|mixes_by_base| {
        let mut text = String::new();
        for (base, mixes) in mixes_by_base {
            writeln!(text, "{base}\t{}", mixes.as_str().unwrap()).unwrap();
        }
        Kitchen::parse(text)
    })
}

fn check_sections(data: &Data, state: &State, case: &Value) {
    let kitchen = kitchen_of(case);
    let base = case["base"].as_str().map(|base| data.by_base[base]);
    let terms = data::words(case["query"].as_str().unwrap());
    let asked = Asked {
        tab: case["tab"].as_str().unwrap(),
        terms: &terms,
        kitchen: kitchen.as_ref(),
        base,
    };
    let base_name = base.map_or("", |base| data.emoji[base].name.as_str());
    let got: Vec<Value> = data
        .sections(&asked, state, NOW)
        .into_iter()
        .map(|section| {
            let items: Vec<Value> = section
                .items
                .iter()
                .map(|item| query::item_json(data, base_name, item))
                .collect();
            json!({"title": section.title, "kind": section.kind.name(), "items": items})
        })
        .collect();
    assert_eq!(
        Value::Array(got),
        case["out"],
        "{} {} {:?}",
        case["tab"],
        case["query"],
        case["base"]
    );
}

fn check_suggest(data: &Data, state: &State, case: &Value) {
    let got: Vec<Value> = data
        .suggest(case["word"].as_str().unwrap(), state, NOW)
        .into_iter()
        .map(|found| json!([found.glyph, found.name]))
        .collect();
    assert_eq!(Value::Array(got), case["out"], "{case}");
}

#[test]
fn data_search_sections_and_suggestions_against_their_python() {
    let data = loaded();
    assert!(data.emoji.len() > 1900 && data.kaomoji.len() > 100);
    let mut states: BTreeMap<i64, State> = BTreeMap::new();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for line in GOLDENS.lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        let kind = case["case"].as_str().unwrap();
        *counts.entry(kind.to_string()).or_default() += 1;
        match kind {
            "words" => {
                let got = data::words(case["text"].as_str().unwrap());
                assert_eq!(json!(got), case["out"], "{case}");
            }
            "score" => check_score(&data, &case),
            "frecency" => check_frecency(&case),
            "state" => check_state(&case),
            "a state" => {
                states.insert(case["n"].as_i64().unwrap(), state_of(&case["state"]));
            }
            "sections" => check_sections(&data, &states[&case["state"].as_i64().unwrap()], &case),
            "suggest" => check_suggest(&data, &states[&case["state"].as_i64().unwrap()], &case),
            other => panic!("{other}"),
        }
    }
    assert!(
        counts["score"] > 2000 && counts["sections"] > 200 && counts["suggest"] > 100,
        "{counts:?}"
    );
}

fn check_mix_flags(data: &Data, case: &Value) {
    let bases: Option<HashSet<String>> = serde_json::from_value(case["keys"].clone()).unwrap();
    let bases = bases.map(|bases| {
        let mut list = String::new();
        for base in &bases {
            writeln!(list, "{base}\tx=y").unwrap();
        }
        data::kitchen_bases(list.as_bytes())
    });
    let got: Vec<bool> = data
        .emoji
        .iter()
        .map(|emoji| data::mixable(bases.as_ref(), emoji))
        .collect();
    assert_eq!(json!(got), case["out"]);
}

fn check_sticker(case: &Value) {
    let path = case["path"].as_str().unwrap();
    assert_eq!(json!(data::sticker_file_name(path)), case["out"], "{case}");
    assert_eq!(stickers::sticker_url(path), case["url"].as_str().unwrap());
}

#[test]
fn mix_flag_and_sticker_names_against_their_python() {
    let data = loaded();
    let (mut flags_checked, mut stickers_checked) = (0, 0);
    for line in PLACE_GOLDENS.lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        match case["case"].as_str().unwrap() {
            "has" => {
                check_mix_flags(&data, &case);
                flags_checked += 1;
            }
            "sticker" => {
                check_sticker(&case);
                stickers_checked += 1;
            }
            _ => {}
        }
    }
    assert_eq!((flags_checked, stickers_checked), (2, 7));
}
