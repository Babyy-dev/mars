#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fs;
use std::path::Path;
use std::process::Command;

use common::LONG_WAIT;
use common::files::{Tree, Watcher};
use mars_core_proto::Role;
use serde_json::{Value, json};

const JOBS: &str = "fileops.jobs";

#[test]
fn renaming_to_the_same_name_succeeds_and_changes_nothing() {
    let tree = Tree::new("rename-same");
    let folder = tree.folder("Same");
    fs::create_dir(folder.join("New folder")).unwrap();
    let core = tree.core(&[]);
    let mut client = core.client(Role::Ctl);
    let kept = client
        .call(
            "files.rename",
            json!({"path": folder.join("New folder"), "name": "New folder"}),
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        kept["path"],
        folder.join("New folder").to_string_lossy().as_ref()
    );
    assert!(folder.join("New folder").is_dir());

    let missing = client
        .call(
            "files.rename",
            json!({"path": folder.join("gone.txt"), "name": "gone.txt"}),
        )
        .unwrap()
        .unwrap_err();
    assert_eq!(missing.code, "failed");

    fs::write(folder.join("Foo"), "foo").unwrap();
    fs::hard_link(folder.join("Foo"), folder.join("foo")).unwrap();
    let linked = client
        .call(
            "files.rename",
            json!({"path": folder.join("Foo"), "name": "foo"}),
        )
        .unwrap()
        .unwrap_err();
    assert_eq!(linked.code, "exists");
    assert!(folder.join("Foo").exists());
}

fn ended(watcher: &mut Watcher, job: &Value) -> Value {
    let rows = watcher.until(JOBS, LONG_WAIT, |rows| {
        rows.as_array().unwrap().iter().any(|row| {
            row["id"] == *job && matches!(row["phase"].as_str(), Some("done" | "failed"))
        })
    });
    rows.as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == *job)
        .unwrap()
        .clone()
}

fn problem_codes(row: &Value) -> Vec<String> {
    row["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|problem| problem["code"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn renaming_an_archive_entry_to_its_own_name_changes_nothing_like_any_rename() {
    let tree = Tree::new("rename-same-archive");
    let made = tree.root.join("made");
    fs::create_dir_all(&made).unwrap();
    fs::write(made.join("top.txt"), "top").unwrap();
    let archive = tree.folder("Downloads").join("kept.zip");
    let packed = Command::new("bsdtar")
        .arg("-a")
        .arg("-cf")
        .arg(&archive)
        .arg("-C")
        .arg(&made)
        .arg("top.txt")
        .status()
        .unwrap();
    assert!(packed.success());
    let before = fs::read(&archive).unwrap();
    let core = tree.core_with_modules("fileops", &[], &[]);
    let mut watcher = Watcher::new(&core, Role::Ctl);
    watcher.follow(JOBS);
    let mut renamed = |path: &Path, name: &str| {
        let started = watcher
            .client
            .call("fileops.rename", json!({"path": path, "name": name}))
            .unwrap()
            .unwrap();
        ended(&mut watcher, &started["job"])
    };
    let kept = renamed(&archive.join("top.txt"), "top.txt");
    assert_eq!(kept["phase"], "done", "{kept}");
    assert!(problem_codes(&kept).is_empty(), "{kept}");
    assert_eq!(fs::read(&archive).unwrap(), before);
    for name in ["missing.txt", "other.txt"] {
        let missing = renamed(&archive.join("missing.txt"), name);
        assert_eq!(problem_codes(&missing), ["gone"], "missing.txt to {name}");
    }
    assert_eq!(fs::read(&archive).unwrap(), before);

    let plain = tree.folder("Plain").join("a.txt");
    fs::write(&plain, "a").unwrap();
    for path in [tree.folder("Downloads").join("missing.zip/top.txt"), plain] {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        for asked in [name.as_str(), "other.txt"] {
            let refused = watcher
                .client
                .call("fileops.rename", json!({"path": path, "name": asked}))
                .unwrap()
                .unwrap_err();
            assert_eq!(refused.code, "read_only", "{} to {asked}", path.display());
        }
    }
}
