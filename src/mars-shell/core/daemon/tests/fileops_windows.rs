#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use common::files::{Tree, Watcher};
use common::{Core, LONG_WAIT, SHORT_WAIT, eventually};
use mars_core_proto::Role;
use serde_json::{Value, json};

const JOBS: &str = "fileops.jobs";

fn phase_of(rows: &Value, job: &str) -> Option<String> {
    rows.as_array()?
        .iter()
        .find(|row| row["id"] == job)
        .and_then(|row| row["phase"].as_str().map(str::to_string))
}

struct Clashing {
    from: PathBuf,
    into: PathBuf,
}

impl Clashing {
    fn new(tree: &Tree, names: &[&str]) -> Clashing {
        let clashing = Clashing {
            from: tree.folder("From"),
            into: tree.folder("Into"),
        };
        for name in names {
            fs::write(clashing.from.join(name), "new").unwrap();
            fs::write(clashing.into.join(name), "old").unwrap();
        }
        clashing
    }

    fn copy(&self, watcher: &mut Watcher, name: &str, window: &str) -> String {
        let started = watcher
            .client
            .call(
                "fileops.copy",
                json!({"sources": [self.from.join(name)], "into": self.into, "window": window}),
            )
            .unwrap()
            .unwrap();
        started["job"].as_str().unwrap().to_string()
    }

    fn kept_old(&self, name: &str) -> bool {
        read(&self.into.join(name)) == "old"
    }
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

fn until_phase(watcher: &mut Watcher, job: &str, phase: &str) {
    watcher.until(JOBS, LONG_WAIT, |rows| {
        phase_of(rows, job).as_deref() == Some(phase)
    });
}

#[test]
fn questions_of_gone_windows_are_canceled_now_and_never_asked_later() {
    let tree = Tree::new("fileops-windows-gone");
    let clashing = Clashing::new(&tree, &["a.txt", "b.txt", "c.txt"]);
    let core = tree.core_with_modules("fileops", &[], &[]);
    let mut watcher = Watcher::new(&core, Role::Ctl);
    watcher.follow(JOBS);

    let gone_asking = clashing.copy(&mut watcher, "a.txt", "files-9-0");
    until_phase(&mut watcher, &gone_asking, "asking");
    let kept = clashing.copy(&mut watcher, "b.txt", "files-1-0");
    let gone_queued = clashing.copy(&mut watcher, "c.txt", "files-9-1");
    until_phase(&mut watcher, &gone_queued, "queued");

    watcher
        .client
        .call("fileops.windows_gone", json!({"prefix": "files-9-"}))
        .unwrap()
        .unwrap();
    until_phase(&mut watcher, &gone_asking, "canceled");
    until_phase(&mut watcher, &kept, "asking");

    watcher
        .client
        .call("fileops.answer", json!({"job": kept, "all": "skip"}))
        .unwrap()
        .unwrap();
    watcher.until(JOBS, LONG_WAIT, |rows| {
        assert_ne!(phase_of(rows, &gone_queued).as_deref(), Some("asking"));
        phase_of(rows, &gone_queued).as_deref() == Some("canceled")
    });
    assert!(clashing.kept_old("a.txt"));
    assert!(clashing.kept_old("b.txt"));
    assert!(clashing.kept_old("c.txt"));
}

#[test]
fn the_explorer_leaving_cancels_its_windows_questions_only() {
    let tree = Tree::new("fileops-explorer-leaving");
    let clashing = Clashing::new(&tree, &["a.txt"]);
    let core = tree.core_with_modules("explorer,fileops", &[], &[]);
    let mut watcher = Watcher::new(&core, Role::Ctl);
    watcher.follow(JOBS);
    let mut explorer = core.client(Role::Ctl);
    explorer
        .call("explorer.ready", json!({"windows": "files-4-"}))
        .unwrap()
        .unwrap();

    let asking = clashing.copy(&mut watcher, "a.txt", "files-4-0");
    until_phase(&mut watcher, &asking, "asking");
    explorer
        .call("explorer.leaving", json!({}))
        .unwrap()
        .unwrap();
    until_phase(&mut watcher, &asking, "canceled");
    assert!(clashing.kept_old("a.txt"));
}

fn ready(core: &Core, windows: &str) -> mars_core_proto::client::Client {
    let mut explorer = core.client(Role::Ctl);
    explorer
        .call("explorer.ready", json!({ "windows": windows }))
        .unwrap()
        .unwrap();
    explorer
}

fn window_process_from_before_this_core(core: &Core) -> Child {
    let lock = core.socket().with_file_name("files.pid");
    let process = Command::new("sh")
        .arg("-c")
        .arg(r#"exec 9>>"$0"; flock -x 9; echo $$ >"$0"; exec sleep 30"#)
        .arg(&lock)
        .spawn()
        .unwrap();
    let pid = process.id().to_string();
    eventually(SHORT_WAIT, || {
        fs::read_to_string(&lock).is_ok_and(|written| written.trim() == pid)
    });
    process
}

#[test]
fn a_window_process_from_before_a_core_restart_that_crashes_cancels_its_windows_questions() {
    let tree = Tree::new("fileops-explorer-crash");
    let clashing = Clashing::new(&tree, &["a.txt"]);
    let core = tree.core_with_modules("explorer,fileops", &[], &[]);
    let mut watcher = Watcher::new(&core, Role::Ctl);
    watcher.follow(JOBS);
    let mut process = window_process_from_before_this_core(&core);
    let windows = format!("files-{}-", process.id());
    let _explorer = ready(&core, &windows);

    let asking = clashing.copy(&mut watcher, "a.txt", &format!("{windows}0"));
    until_phase(&mut watcher, &asking, "asking");
    process.kill().unwrap();
    process.wait().unwrap();
    until_phase(&mut watcher, &asking, "canceled");
    assert!(clashing.kept_old("a.txt"));
}

#[test]
fn a_window_process_replaced_by_a_new_one_cancels_the_old_windows_questions() {
    let tree = Tree::new("fileops-explorer-replaced");
    let clashing = Clashing::new(&tree, &["a.txt", "b.txt"]);
    let core = tree.core_with_modules("explorer,fileops", &[], &[]);
    let mut watcher = Watcher::new(&core, Role::Ctl);
    watcher.follow(JOBS);
    let _old = ready(&core, "files-4-");
    let old_asking = clashing.copy(&mut watcher, "a.txt", "files-4-0");
    until_phase(&mut watcher, &old_asking, "asking");

    let _new = ready(&core, "files-5-");
    until_phase(&mut watcher, &old_asking, "canceled");
    let new_asking = clashing.copy(&mut watcher, "b.txt", "files-5-0");
    until_phase(&mut watcher, &new_asking, "asking");
}

fn zipped_with_a_password(tree: &Tree) -> PathBuf {
    let made = tree.root.join("made");
    fs::create_dir_all(made.join("top")).unwrap();
    fs::write(made.join("top/a.txt"), "secret text").unwrap();
    let zip = tree.folder("Downloads").join("enc.zip");
    let zipped = Command::new("7z")
        .args(["a", "-bd", "-psecret", "-tzip"])
        .arg(&zip)
        .arg("top")
        .current_dir(&made)
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(zipped.success());
    zip
}

fn asks_for_a_password(rows: &Value) -> bool {
    rows.as_array()
        .into_iter()
        .flatten()
        .any(|row| row["kind"] == "files.archive_password")
}

#[test]
fn a_password_question_of_a_leaving_window_process_is_canceled() {
    let tree = Tree::new("fileops-explorer-password");
    let zip = zipped_with_a_password(&tree);
    let into = tree.folder("Out");
    let core = tree.core_with_modules("explorer,files,fileops", &[], &[]);
    let mut watcher = Watcher::new(&core, Role::Ctl);
    watcher.follow(JOBS);
    watcher.follow("prompts");
    let mut explorer = ready(&core, "files-4-");

    let started = watcher
        .client
        .call(
            "fileops.extract",
            json!({"sources": [zip.join("top/a.txt")], "into": into, "window": "files-4-0"}),
        )
        .unwrap()
        .unwrap();
    let job = started["job"].as_str().unwrap();
    watcher.until("prompts", LONG_WAIT, asks_for_a_password);
    explorer
        .call("explorer.leaving", json!({}))
        .unwrap()
        .unwrap();
    until_phase(&mut watcher, job, "canceled");
    watcher.until("prompts", SHORT_WAIT, |rows| !asks_for_a_password(rows));
    assert!(!into.join("a.txt").exists());
}
