#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fs;
use std::path::Path;

use common::files::{Tree, Watcher, inotify_fds};
use common::{SHORT_WAIT, eventually};
use mars_core_proto::Role;
use serde_json::{Value, json};

const ITEMS: &str = "trash.items/deleted-desc";
const SUMMARY: &str = "trash.summary/all";

fn ours<'rows>(rows: &'rows Value, tree: &Tree) -> Vec<&'rows Value> {
    rows.as_array()
        .into_iter()
        .flatten()
        .filter(|row| {
            row["path"]
                .as_str()
                .is_some_and(|path| Path::new(path).starts_with(&tree.root))
        })
        .collect()
}

fn names(rows: &[&Value]) -> Vec<String> {
    let mut names: Vec<String> = rows
        .iter()
        .filter_map(|row| row["name"].as_str().map(str::to_string))
        .collect();
    names.sort();
    names
}

fn home_count(summary: &Value, tree: &Tree) -> Option<u64> {
    let trash = tree.home.join(".local/share/Trash");
    summary["trashes"]
        .as_array()?
        .iter()
        .find(|entry| entry["path"] == json!(trash))
        .and_then(|entry| entry["count"].as_u64())
}

#[test]
fn trashed_files_arrive_as_rows_and_the_watch_goes_with_the_last_follower() {
    let tree = Tree::new("trash-view");
    let folder = tree.folder("Documents/Work");
    for name in ["a b.txt", "report.pdf", "late.txt"] {
        fs::write(folder.join(name), name).unwrap();
    }
    let core = tree.core_with_modules("files,trash", &[], &[]);
    let mut client = core.client(Role::Ctl);
    let mut watcher = Watcher::new(&core, Role::Ctl);
    watcher.follow(ITEMS);
    watcher.follow(SUMMARY);
    watcher.until(SUMMARY, SHORT_WAIT, |summary| {
        home_count(summary, &tree).is_none()
    });
    client
        .call(
            "files.trash",
            json!({"paths": [folder.join("a b.txt"), folder.join("report.pdf")]}),
        )
        .unwrap()
        .unwrap();
    let rows = watcher.until(ITEMS, SHORT_WAIT, |rows| ours(rows, &tree).len() == 2);
    let rows = ours(&rows, &tree);
    assert_eq!(names(&rows), ["a b.txt", "report.pdf"]);
    let trash = tree.home.join(".local/share/Trash");
    let pdf = rows.iter().find(|row| row["name"] == "report.pdf").unwrap();
    assert_eq!(pdf["id"], json!(trash.join("files/report.pdf")));
    assert_eq!(pdf["original"], json!(folder.join("report.pdf")));
    assert_eq!(pdf["original_folder"], "~/Documents/Work");
    assert_eq!(pdf["kind"], "pdf");
    assert_eq!(pdf["orphan"], false);
    assert_eq!(pdf["drive"], json!(null));
    assert_eq!(pdf["trash"], json!(trash));
    assert_eq!(pdf["trash_name"], "report.pdf");
    assert!(pdf["deleted"].as_i64().unwrap() > 0);
    assert!(pdf["inode"].as_u64().unwrap() > 0);

    client
        .call("files.trash", json!({"paths": [folder.join("late.txt")]}))
        .unwrap()
        .unwrap();
    fs::write(trash.join("files/stray"), "no info").unwrap();
    fs::write(
        trash.join("info/lost.trashinfo"),
        "[Trash Info]\nPath=/x/lost\n",
    )
    .unwrap();
    let rows = watcher.until(ITEMS, SHORT_WAIT, |rows| ours(rows, &tree).len() == 4);
    let rows = ours(&rows, &tree);
    assert_eq!(names(&rows), ["a b.txt", "late.txt", "report.pdf", "stray"]);
    let stray = rows.iter().find(|row| row["name"] == "stray").unwrap();
    assert_eq!(stray["orphan"], true);
    assert_eq!(stray["original"], json!(null));
    assert_eq!(stray["deleted"], json!(null));
    watcher.until(SUMMARY, SHORT_WAIT, |summary| {
        home_count(summary, &tree) == Some(4) && summary["empty"] == false
    });

    fs::remove_file(trash.join("files/stray")).unwrap();
    watcher.until(ITEMS, SHORT_WAIT, |rows| ours(rows, &tree).len() == 3);

    watcher.client.unsub(&[ITEMS, SUMMARY]).unwrap();
    eventually(SHORT_WAIT, || inotify_fds(core.pid()) == 0);
}

#[test]
fn the_same_name_trashed_twice_keeps_its_name_and_its_own_folder() {
    let tree = Tree::new("trash-twice");
    let first = tree.folder("First");
    let second = tree.folder("Second");
    fs::write(first.join("a.txt"), "1").unwrap();
    fs::write(second.join("a.txt"), "2").unwrap();
    let core = tree.core_with_modules("files,trash", &[], &[]);
    let mut client = core.client(Role::Ctl);
    client
        .call("files.trash", json!({"paths": [first.join("a.txt")]}))
        .unwrap()
        .unwrap();
    client
        .call("files.trash", json!({"paths": [second.join("a.txt")]}))
        .unwrap()
        .unwrap();
    let mut watcher = Watcher::new(&core, Role::Ctl);
    let by_name = "trash.items/name";
    watcher.follow(by_name);
    let rows = watcher.until(by_name, SHORT_WAIT, |rows| ours(rows, &tree).len() == 2);
    let rows = ours(&rows, &tree);
    assert_eq!(names(&rows), ["a.txt", "a.txt"]);
    let mut folders: Vec<&str> = rows
        .iter()
        .filter_map(|row| row["original_folder"].as_str())
        .collect();
    folders.sort_unstable();
    assert_eq!(folders, ["~/First", "~/Second"]);
    let mut trash_names: Vec<&str> = rows
        .iter()
        .filter_map(|row| row["trash_name"].as_str())
        .collect();
    trash_names.sort_unstable();
    assert_eq!(trash_names, ["a.txt", "a.txt.2"]);
    assert_eq!(rows[0]["mime"], "text/plain");
    assert_eq!(rows[1]["mime"], "text/plain");
}
