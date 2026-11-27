#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::Core;
use common::LONG_WAIT;
use common::files::{Tree, Watcher, trashed};
use mars_core_proto::Role;
use serde_json::{Value, json};

const JOBS: &str = "fileops.jobs";

fn trashed_once(tree: &Tree, core: &Core) -> PathBuf {
    let folder = tree.folder("Documents");
    fs::write(folder.join("a.txt"), "a").unwrap();
    trashed(core, &json!([folder.join("a.txt")]));
    tree.home.join(".local/share/Trash")
}

fn listing(trash: &Path) -> Vec<String> {
    let mut names: Vec<String> = ["files", "info"]
        .iter()
        .flat_map(|part| fs::read_dir(trash.join(part)).unwrap())
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn nothing_inside_the_trash_or_holding_it_goes_to_the_trash_again() {
    let tree = Tree::new("trash-in-trash-fileops");
    let core = tree.core_with_modules("files,fileops", &[], &[]);
    let mut watcher = Watcher::new(&core, Role::Ctl);
    let trash = trashed_once(&tree, &core);
    let before = listing(&trash);
    watcher.follow(JOBS);
    let started = watcher
        .client
        .call(
            "fileops.trash",
            json!({"paths": [
                trash.join("files/a.txt"),
                trash.join("info/a.txt.trashinfo"),
                trash.join("files"),
                trash.join("info"),
            ]}),
        )
        .unwrap()
        .unwrap();
    let job = started["job"].as_str().unwrap().to_string();
    let rows = watcher.until(JOBS, LONG_WAIT, |rows| {
        row(rows, &job).is_some_and(|row| row["phase"] == "done")
    });
    let problems = row(&rows, &job).unwrap()["problems"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(problems.len(), 4, "{problems:?}");
    assert_eq!(row(&rows, &job).unwrap()["trashless"], 0);
    assert!(row(&rows, &job).unwrap()["forever"].is_null());
    for problem in &problems {
        assert_eq!(problem["code"], "no_trash");
        assert!(
            problem["msg"]
                .as_str()
                .unwrap()
                .contains("already in the Trash"),
            "{problem}"
        );
    }
    assert_eq!(listing(&trash), before);
}

fn row<'rows>(rows: &'rows Value, job: &str) -> Option<&'rows Value> {
    rows.as_array()?.iter().find(|row| row["id"] == job)
}
