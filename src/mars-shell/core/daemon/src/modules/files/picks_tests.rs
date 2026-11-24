use std::path::{Path, PathBuf};

use serde_json::json;

use super::memory::{AppMemory, Memory};
use super::picks;
use crate::util::file_chooser::{AskingApp, Choice, PickArgs, PickMode};

fn save_from(app: &str) -> PickArgs {
    PickArgs {
        mode: PickMode::Save,
        app: AskingApp {
            id: Some(app.into()),
            name: app.into(),
            icon: None,
        },
        folder: Some(PathBuf::from("/suggested")),
        ..PickArgs::default()
    }
}

fn remembering(app: &str, folder: &str) -> Memory {
    let mut memory = Memory::default();
    memory.remember_app(
        &format!("app:{app}"),
        AppMemory {
            folder: Some(PathBuf::from(folder)),
            ..AppMemory::default()
        },
    );
    memory
}

#[test]
fn the_folder_an_app_suggests_comes_before_the_one_it_last_used() {
    let memory = remembering("editor", "/last-used");
    let request = picks::request(save_from("editor")).unwrap();
    let folders = request.start_folders(&memory);
    assert_eq!(
        folders[..2],
        [PathBuf::from("/suggested"), PathBuf::from("/last-used")]
    );

    let mut with_file = save_from("editor");
    with_file.file = Some(PathBuf::from("/project/notes.txt"));
    let request = picks::request(with_file).unwrap();
    assert_eq!(request.start_folders(&memory)[0], PathBuf::from("/project"));
}

#[test]
fn a_choice_starts_at_its_default_only_when_the_choice_takes_it() {
    let listed = |default: &str| {
        let options = vec![("a".into(), "A".into()), ("b".into(), "B".into())];
        Choice("list".into(), "List".into(), options, default.into())
    };
    let check = |default: &str| Choice("check".into(), "Check".into(), Vec::new(), default.into());
    let mut args = save_from("editor");
    args.choices = vec![
        listed("b"),
        listed(""),
        listed("c"),
        check("true"),
        check(""),
        check("yes"),
    ];
    let request = picks::request(args).unwrap();
    let row = request.prompt_row(&Memory::default(), Path::new("/suggested"));
    let values: Vec<_> = row["choices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|choice| choice["value"].clone())
        .collect();
    assert_eq!(
        values,
        [
            json!("b"),
            json!("a"),
            json!("a"),
            json!("true"),
            json!("false"),
            json!("false")
        ]
    );
    assert_eq!(row["choices"][3]["options"], json!([]));
    assert_eq!(
        row["choices"][0]["options"][1],
        json!({"id": "b", "label": "B"})
    );
}

#[test]
fn a_choice_answers_the_ui_s_value_only_when_it_takes_it() {
    let options = vec![
        ("lf".into(), "Unix".into()),
        ("crlf".into(), "Windows".into()),
    ];
    let eol = Choice("eol".into(), "Line endings".into(), options, "lf".into());
    let picked = |pairs: &[(&str, &str)]| {
        let pairs: Vec<(String, String)> = pairs
            .iter()
            .map(|(id, value)| (id.to_string(), value.to_string()))
            .collect();
        eol.answered(&pairs)
    };
    let answer = |value: &str| ("eol".to_string(), value.to_string());
    assert_eq!(picked(&[("eol", "crlf")]), answer("crlf"));
    assert_eq!(picked(&[("eol", "cr")]), answer("lf"));
    assert_eq!(picked(&[("other", "crlf")]), answer("lf"));
    assert_eq!(picked(&[]), answer("lf"));
}

#[test]
fn offered_choices_drop_empty_and_repeated_ids_and_stay_within_bounds() {
    let entry = |id: &str| (id.to_string(), "x".repeat(1000));
    let options: Vec<(String, String)> = (0..200)
        .map(|n| entry(&n.to_string()))
        .chain([entry(""), entry("1")])
        .collect();
    let mut choices = vec![
        Choice(String::new(), "empty".into(), Vec::new(), String::new()),
        Choice("a".into(), "x".repeat(1000), options, "0".into()),
        Choice("a".into(), "again".into(), Vec::new(), String::new()),
    ];
    choices.extend((0..40).map(|n| Choice(format!("c{n}"), "c".into(), Vec::new(), String::new())));
    let offered = Choice::offered(choices);
    assert_eq!(offered.len(), 16);
    assert_eq!(offered[0].0, "a");
    assert_eq!(offered[0].1.chars().count(), 200);
    assert_eq!(offered[0].2.len(), 64);
    assert!(
        offered[0]
            .2
            .iter()
            .all(|(id, label)| !id.is_empty() && label.chars().count() == 200)
    );
}
