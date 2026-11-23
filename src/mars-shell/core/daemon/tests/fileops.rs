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

fn row<'rows>(rows: &'rows Value, job: &str) -> Option<&'rows Value> {
    rows.as_array()?.iter().find(|row| row["id"] == job)
}

fn phase_of(rows: &Value, job: &str) -> Option<String> {
    row(rows, job).and_then(|row| row["phase"].as_str().map(str::to_string))
}

#[test]
fn a_clashing_copy_asks_once_and_replace_sends_the_old_file_to_the_trash() {
    let tree = Tree::new("fileops-replace");
    let from = tree.folder("From");
    let into = tree.folder("Into");
    fs::write(from.join("report.txt"), "new").unwrap();
    fs::write(into.join("report.txt"), "old").unwrap();
    fs::write(from.join("other.txt"), "other").unwrap();
    let core = tree.core_with_modules("fileops", &[], &[]);
    let mut watcher = Watcher::new(&core, Role::Ctl);
    watcher.follow(JOBS);
    let started = watcher
        .client
        .call(
            "fileops.copy",
            json!({"sources": [from.join("report.txt"), from.join("other.txt")], "into": into, "window": "w1"}),
        )
        .unwrap()
        .unwrap();
    let job = started["job"].as_str().unwrap().to_string();
    let asking = watcher.until(JOBS, LONG_WAIT, |rows| {
        phase_of(rows, &job).as_deref() == Some("asking")
    });
    let asked = row(&asking, &job).unwrap();
    assert_eq!(asked["ask"]["count"], 1);
    assert_eq!(asked["window"], "w1");
    assert_eq!(fs::read_to_string(into.join("report.txt")).unwrap(), "old");

    watcher
        .client
        .call("fileops.answer", json!({"job": job, "all": "replace"}))
        .unwrap()
        .unwrap();
    let done = watcher.until(JOBS, LONG_WAIT, |rows| {
        phase_of(rows, &job).as_deref() == Some("done")
    });
    let done = row(&done, &job).unwrap();
    assert_eq!(done["items_done"], 2);
    assert_eq!(done["fraction"], 1.0);
    assert_eq!(done["problems"], json!([]));
    assert_eq!(fs::read_to_string(into.join("report.txt")).unwrap(), "new");
    assert_eq!(fs::read_to_string(into.join("other.txt")).unwrap(), "other");
    let trash = tree.home.join(".local/share/Trash");
    assert_eq!(
        fs::read_to_string(trash.join("files/report.txt")).unwrap(),
        "old"
    );
    let info = fs::read_to_string(trash.join("info/report.txt.trashinfo")).unwrap();
    assert!(info.contains("/Into/report.txt"), "{info}");
    let leftovers: Vec<_> = fs::read_dir(&into)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name())
        .collect();
    assert_eq!(leftovers.len(), 2, "{leftovers:?}");

    watcher
        .client
        .call("fileops.dismiss", json!({"job": job}))
        .unwrap()
        .unwrap();
    watcher.until(JOBS, LONG_WAIT, |rows| row(rows, &job).is_none());
}

#[test]
fn refusals_come_before_a_job_and_a_dev_core_changes_nothing() {
    let tree = Tree::new("fileops-refuse");
    let folder = tree.folder("Box/Inner");
    let core = tree.core_with_modules("fileops", &[], &[]);
    let mut client = core.client(Role::Ctl);
    let into_itself = client
        .call(
            "fileops.move",
            json!({"sources": [tree.home.join("Box")], "into": folder}),
        )
        .unwrap()
        .unwrap_err();
    assert_eq!(into_itself.code, "into_itself");
    let relative = client
        .call("fileops.copy", json!({"sources": ["Box"], "into": folder}))
        .unwrap()
        .unwrap_err();
    assert_eq!(relative.code, "bad_request");

    let observing = tree.core_with_modules("fileops", &["--observe"], &[]);
    let mut looker = observing.client(Role::Ctl);
    let denied = looker
        .call("fileops.delete", json!({"paths": [folder]}))
        .unwrap()
        .unwrap_err();
    assert_eq!(denied.code, "denied");
    assert!(folder.is_dir());
}
