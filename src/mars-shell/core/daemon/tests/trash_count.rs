#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fs;

use common::SHORT_WAIT;
use common::files::{Tree, Watcher};
use mars_core_proto::Role;
use serde_json::{Value, json};

const ITEMS: &str = "trash.items/deleted-desc";
const SUMMARY: &str = "trash.summary/all";

fn home_count(summary: &Value, tree: &Tree) -> Option<u64> {
    let trash = tree.home.join(".local/share/Trash");
    summary["trashes"]
        .as_array()?
        .iter()
        .find(|entry| entry["path"] == json!(trash))
        .and_then(|entry| entry["count"].as_u64())
}

fn our_rows(rows: &Value, tree: &Tree) -> usize {
    rows.as_array()
        .into_iter()
        .flatten()
        .filter(|row| {
            row["path"]
                .as_str()
                .is_some_and(|path| path.starts_with(tree.root.to_str().unwrap()))
        })
        .count()
}

#[test]
fn the_count_alone_follows_the_trash_and_rows_come_when_a_list_opens() {
    let tree = Tree::new("trash-count");
    let folder = tree.folder("Documents");
    for name in ["one.txt", "two.txt"] {
        fs::write(folder.join(name), name).unwrap();
    }
    let core = tree.core_with_modules("files,trash", &[], &[]);
    let mut client = core.client(Role::Ctl);
    let mut watcher = Watcher::new(&core, Role::Ctl);
    watcher.follow(SUMMARY);
    client
        .call(
            "files.trash",
            json!({"paths": [folder.join("one.txt"), folder.join("two.txt")]}),
        )
        .unwrap()
        .unwrap();
    watcher.until(SUMMARY, SHORT_WAIT, |summary| {
        home_count(summary, &tree) == Some(2)
    });
    let trash = tree.home.join(".local/share/Trash");
    fs::write(trash.join("files/stray"), "no info").unwrap();
    watcher.until(SUMMARY, SHORT_WAIT, |summary| {
        home_count(summary, &tree) == Some(3)
    });

    watcher.follow(ITEMS);
    watcher.until(ITEMS, SHORT_WAIT, |rows| our_rows(rows, &tree) == 3);

    watcher.client.unsub(&[ITEMS]).unwrap();
    fs::remove_file(trash.join("files/stray")).unwrap();
    watcher.until(SUMMARY, SHORT_WAIT, |summary| {
        home_count(summary, &tree) == Some(2) && summary["empty"] == false
    });
}
