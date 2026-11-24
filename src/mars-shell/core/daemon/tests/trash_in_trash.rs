#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::LONG_WAIT;
use common::files::{Tree, Watcher};
use mars_core_proto::Role;
use mars_core_proto::client::Client;
use serde_json::{Value, json};

const JOBS: &str = "fileops.jobs";

fn trashed_once(tree: &Tree, client: &mut Client) -> PathBuf {
    let folder = tree.folder("Documents");
    fs::write(folder.join("a.txt"), "a").unwrap();
    client
        .call("files.trash", json!({"paths": [folder.join("a.txt")]}))
        .unwrap()
        .unwrap();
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
fn the_picker_refuses_to_trash_anything_inside_the_trash() {
    let tree = Tree::new("trash-in-trash-picker");
    let core = tree.core(&[]);
    let mut client = core.client(Role::Ctl);
    let trash = trashed_once(&tree, &mut client);
    let before = listing(&trash);
    for path in [
        trash.join("files/a.txt"),
        trash.join("info/a.txt.trashinfo"),
        trash.join("files"),
        trash.join("info"),
    ] {
        let refused = client
            .call("files.trash", json!({"paths": [path]}))
            .unwrap()
            .unwrap_err();
        assert_eq!(refused.code, "no_trash", "{}", path.display());
        assert_eq!(refused.detail.as_ref().unwrap()["refused"], json!([0]));
        assert!(
            refused.msg.contains("already in the Trash"),
            "{}",
            refused.msg
        );
    }
    assert_eq!(listing(&trash), before);
}

#[test]
fn a_trash_row_dropped_on_the_trash_stays_where_it_is() {
    let tree = Tree::new("trash-in-trash-fileops");
    let core = tree.core_with_modules("files,fileops", &[], &[]);
    let mut watcher = Watcher::new(&core, Role::Ctl);
    let trash = trashed_once(&tree, &mut watcher.client);
    let before = listing(&trash);
    watcher.follow(JOBS);
    let started = watcher
        .client
        .call(
            "fileops.trash",
            json!({"paths": [trash.join("files/a.txt"), trash.join("info")]}),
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
    assert_eq!(problems.len(), 2, "{problems:?}");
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
