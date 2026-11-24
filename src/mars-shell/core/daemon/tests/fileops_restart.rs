#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fs;

use common::LONG_WAIT;
use common::files::{Tree, Watcher};
use mars_core_proto::Role;
use serde_json::{Value, json};

const JOBS: &str = "fileops.jobs";

fn phase_of(rows: &Value, job: &str) -> Option<String> {
    rows.as_array()?
        .iter()
        .find(|row| row["id"] == job)
        .and_then(|row| row["phase"].as_str().map(str::to_string))
}

#[test]
fn a_cut_off_empty_trash_is_not_rerun_by_retry() {
    let tree = Tree::new("fileops-retry-cut-off");
    let trash = tree.folder(".local/share/Trash");
    fs::create_dir_all(trash.join("files")).unwrap();
    fs::create_dir_all(trash.join("info")).unwrap();
    fs::write(trash.join("files/new.txt"), "trashed after the restart").unwrap();
    fs::write(
        trash.join("info/new.txt.trashinfo"),
        "[Trash Info]\nPath=/tmp/new.txt\nDeletionDate=2026-11-24T10:00:00\n",
    )
    .unwrap();
    let mut core = tree.core_with_modules("fileops", &[], &[]);
    let journals = core.dir.join("state/mars/fileops");
    fs::create_dir_all(&journals).unwrap();
    let first_line = json!({"kind": "empty", "sources": [trash], "started": 1.0});
    fs::write(journals.join("5.empty.jsonl"), format!("{first_line}\n")).unwrap();
    core.restart();
    let mut watcher = Watcher::new(&core, Role::Ctl);
    watcher.follow(JOBS);
    watcher.until(JOBS, LONG_WAIT, |rows| {
        phase_of(rows, "5").as_deref() == Some("interrupted")
    });

    let refused = watcher
        .client
        .call("fileops.retry", json!({"job": "5"}))
        .unwrap()
        .unwrap_err();

    assert_eq!(refused.code, "bad_request");
    assert!(refused.msg.contains("fileops.continue"), "{}", refused.msg);
    let rows = watcher.until(JOBS, LONG_WAIT, |rows| phase_of(rows, "5").is_some());
    assert_eq!(phase_of(&rows, "5").as_deref(), Some("interrupted"));
    assert!(trash.join("files/new.txt").exists());
    assert!(trash.join("info/new.txt.trashinfo").exists());
}
