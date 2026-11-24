#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::files::{Tree, Watcher, folder_topic, inotify_watches};
use common::{LONG_WAIT, SHORT_WAIT, eventually};
use mars_core_proto::client::Client;
use mars_core_proto::{Role, topic};
use serde_json::{Value, json};

fn children(pid: u32) -> usize {
    fs::read_dir(format!("/proc/{pid}/task"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|task| fs::read_to_string(task.path().join("children")).ok())
        .map(|listed| listed.split_whitespace().count())
        .sum()
}

fn zipped(tree: &Path, archive: &Path) {
    let made = Command::new("bsdtar")
        .arg("-a")
        .arg("-cf")
        .arg(archive)
        .arg("-C")
        .arg(tree)
        .args(["dir", "top.txt"])
        .status()
        .unwrap();
    assert!(made.success());
}

#[test]
fn an_archive_browses_like_a_read_only_folder_and_leaves_nothing_behind() {
    let tree = Tree::new("archive");
    let made = tree.root.join("made");
    fs::create_dir_all(made.join("dir/inner")).unwrap();
    fs::write(made.join("dir/a.txt"), "a").unwrap();
    fs::write(made.join("dir/inner/b.txt"), "b").unwrap();
    fs::write(made.join("top.txt"), "top").unwrap();
    let downloads = tree.folder("Downloads");
    let archive = downloads.join("foo.zip");
    zipped(&made, &archive);
    let runtime = tree.root.join("run");
    fs::create_dir_all(&runtime).unwrap();
    let core = tree.core_with_modules(
        "files,fileops",
        &[],
        &[("XDG_RUNTIME_DIR", &runtime.to_string_lossy())],
    );
    let watches_before = inotify_watches(core.pid());

    let mut watcher = Watcher::new(&core, Role::Ctl);
    let inner = archive.join("dir");
    let rows = folder_topic("name", "hidden", "all", &inner);
    watcher.follow(&rows);
    assert_eq!(
        watcher.names(&rows, SHORT_WAIT, &["inner", "a.txt"]).len(),
        2
    );
    let listed = watcher.until(&rows, SHORT_WAIT, |_| true);
    assert_eq!(listed[0]["kind"], "folder");
    assert_eq!(listed[1]["size"], 1);
    let place = topic::join("files.place", &[&inner.to_string_lossy()]);
    watcher.follow(&place);
    let state = watcher.until(&place, SHORT_WAIT, |state| {
        state["archive"]["loading"] == false
    });
    assert_eq!(state["archive"]["path"], archive.to_string_lossy().as_ref());
    assert!(!state["archive"]["format"].as_str().unwrap().is_empty());
    assert_eq!(state["archive"]["writable"], true);
    assert_eq!(state["trash"], "none");

    let mut caller = core.client(Role::Ctl);
    let opened = caller
        .call("files.unpack", json!({"path": inner.join("a.txt")}))
        .unwrap()
        .unwrap();
    let copy = Path::new(opened["path"].as_str().unwrap()).to_path_buf();
    assert!(copy.starts_with(core.dir.join("memory/files/archives")));
    assert_eq!(fs::read_to_string(&copy).unwrap(), "a");
    let refused = caller
        .call(
            "fileops.move",
            json!({"sources": [inner.join("a.txt")], "into": downloads}),
        )
        .unwrap()
        .unwrap_err();
    assert_eq!(refused.code, "read_only");

    watcher.client.unsub(&[&rows, &place]).unwrap();
    eventually(SHORT_WAIT, || {
        children(core.pid()) == 0 && !copy.exists() && inotify_watches(core.pid()) <= watches_before
    });
}

const PROMPTS: &str = "prompts";
const KIND: &str = "files.archive_password";
const JOBS: &str = "fileops.jobs";

fn passworded(tree: &Path, archive: &Path, switches: &[&str]) {
    let made = Command::new("7z")
        .args(["a", "-bd", "-psecret"])
        .args(switches)
        .arg(archive)
        .arg("top")
        .current_dir(tree)
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(made.success());
}

fn asking(watcher: &mut Watcher, name: &str, failed: u64) -> String {
    let rows = watcher.until(PROMPTS, LONG_WAIT, |rows| {
        rows.as_array().into_iter().flatten().any(|row| {
            row["kind"] == KIND
                && row["name"] == name
                && row["phase"] == "asking"
                && row["failed"] == failed
        })
    });
    let row = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["kind"] == KIND && row["name"] == name)
        .unwrap();
    assert_eq!(row["error"].is_null(), failed == 0, "{row}");
    row["id"].as_str().unwrap().to_string()
}

fn none_asking(rows: &Value) -> bool {
    !rows
        .as_array()
        .into_iter()
        .flatten()
        .any(|row| row["kind"] == KIND)
}

fn answer(ui: &mut Client, prompt: &str, text: &str) {
    ui.call("prompt.answer", json!({"id": prompt, "text": text}))
        .unwrap()
        .unwrap();
}

#[test]
fn an_encrypted_archive_asks_once_for_browsing_opening_and_copying_out() {
    let tree = Tree::new("archive-password");
    let made = tree.root.join("made");
    fs::create_dir_all(made.join("top")).unwrap();
    fs::write(made.join("top/a.txt"), "secret text").unwrap();
    let downloads = tree.folder("Downloads");
    let headers = downloads.join("headers.7z");
    let zip = downloads.join("enc.zip");
    passworded(&made, &headers, &["-mhe=on"]);
    passworded(&made, &zip, &["-tzip"]);
    let core = tree.core_with_modules("files,fileops", &[], &[]);
    let mut watcher = Watcher::new(&core, Role::Ctl);
    let mut caller = core.client(Role::Ctl);
    let mut ui = core.client(Role::Ui);
    watcher.follow(PROMPTS);

    let rows = folder_topic("name", "hidden", "all", &headers.join("top"));
    watcher.follow(&rows);
    let prompt = asking(&mut watcher, "headers.7z", 0);
    answer(&mut ui, &prompt, "wrong");
    assert_eq!(asking(&mut watcher, "headers.7z", 1), prompt);
    answer(&mut ui, &prompt, "secret");
    assert_eq!(watcher.names(&rows, LONG_WAIT, &["a.txt"]), ["a.txt"]);
    watcher.until(PROMPTS, SHORT_WAIT, none_asking);

    let zip_rows = folder_topic("name", "hidden", "all", &zip.join("top"));
    watcher.follow(&zip_rows);
    assert_eq!(watcher.names(&zip_rows, LONG_WAIT, &["a.txt"]), ["a.txt"]);
    let mut opener = core.client(Role::Ctl);
    let entry = zip.join("top/a.txt");
    let opening = std::thread::spawn(move || {
        opener
            .call("files.unpack", json!({ "path": entry }))
            .unwrap()
            .unwrap()
    });
    let prompt = asking(&mut watcher, "enc.zip", 0);
    answer(&mut ui, &prompt, "secret");
    let opened = opening.join().unwrap();
    let copy = PathBuf::from(opened["path"].as_str().unwrap());
    assert_eq!(fs::read_to_string(&copy).unwrap(), "secret text");
    watcher.until(PROMPTS, SHORT_WAIT, none_asking);

    let into = tree.folder("Out");
    extracted_without_asking(&mut watcher, &mut caller, &[&headers, &zip], &into);
}

fn extracted_without_asking(
    watcher: &mut Watcher,
    caller: &mut Client,
    archives: &[&Path],
    into: &Path,
) {
    for archive in archives {
        caller
            .call(
                "fileops.extract",
                json!({"sources": [archive.join("top/a.txt")], "into": into, "on_clash": "keep_both"}),
            )
            .unwrap()
            .unwrap();
    }
    watcher.follow(JOBS);
    watcher.until(JOBS, LONG_WAIT, |jobs| {
        jobs.as_array().is_some_and(|jobs| {
            jobs.len() == archives.len() && jobs.iter().all(|job| job["phase"] == "done")
        })
    });
    let mut landed: Vec<String> = fs::read_dir(into)
        .unwrap()
        .map(|entry| fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect();
    landed.sort();
    assert_eq!(landed, vec!["secret text"; archives.len()]);
    assert!(none_asking(&watcher.until(PROMPTS, SHORT_WAIT, |_| true)));
}
