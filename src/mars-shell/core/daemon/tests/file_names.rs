#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use common::files::{Tree, Watcher, ask, folder_topic};
use common::{LONG_WAIT, SHORT_WAIT, eventually};
use mars_core_proto::client::Client;
use mars_core_proto::{Role, topic};
use serde_json::{Value, json};

const LATIN1_FILE: &[u8] = b"caf\xe9.txt";
const LATIN1_FOLDER: &[u8] = b"d\xe9j\xe0";
const TRASH_ROWS: &str = "trash.items/deleted-desc";

fn named(folder: &Path, name: &[u8]) -> PathBuf {
    folder.join(OsStr::from_bytes(name))
}

fn row_shown_as(rows: &Value, shown: &str) -> Option<Value> {
    rows.as_array()?
        .iter()
        .find(|row| row["name"] == shown)
        .cloned()
}

fn listed(watcher: &mut Watcher, topic: &str, shown: &str) -> Value {
    let rows = watcher.until(topic, LONG_WAIT, |rows| row_shown_as(rows, shown).is_some());
    row_shown_as(&rows, shown).unwrap()
}

#[test]
fn names_that_are_not_utf8_list_rename_and_open_by_their_exact_bytes() {
    let tree = Tree::new("names-rename");
    let folder = tree.folder("Odd");
    fs::write(named(&folder, LATIN1_FILE), "kept").unwrap();
    fs::create_dir(named(&folder, LATIN1_FOLDER)).unwrap();
    fs::write(named(&folder, LATIN1_FOLDER).join("inner.txt"), "in").unwrap();
    let core = tree.core(&[]);
    let mut watcher = Watcher::new(&core, Role::Ctl);
    let topic = folder_topic("name", "hidden", "all", &folder);
    watcher.follow(&topic);
    let file = listed(&mut watcher, &topic, "caf\u{fffd}.txt");
    assert_ne!(
        file["path"],
        json!(named(&folder, LATIN1_FILE).to_string_lossy())
    );
    assert_eq!(file["image"], false);

    let opened = file["path"].as_str().unwrap();
    let peeked = watcher
        .client
        .call("files.peek", json!({"path": opened}))
        .unwrap()
        .unwrap();
    assert_eq!(peeked["text"], "kept");

    let renamed = watcher
        .client
        .call("files.rename", json!({"path": opened, "name": "plain.txt"}))
        .unwrap()
        .unwrap();
    assert_eq!(renamed["path"], json!(folder.join("plain.txt")));
    assert_eq!(
        fs::read_to_string(folder.join("plain.txt")).unwrap(),
        "kept"
    );
    assert!(!named(&folder, LATIN1_FILE).exists());

    let inside = listed(&mut watcher, &topic, "d\u{fffd}j\u{fffd}");
    let inside_topic = topic::join(
        "files.folder",
        &["name", "hidden", "all", inside["path"].as_str().unwrap()],
    );
    watcher.follow(&inside_topic);
    listed(&mut watcher, &inside_topic, "inner.txt");
    fs::write(named(&named(&folder, LATIN1_FOLDER), LATIN1_FILE), "late").unwrap();
    let late = listed(&mut watcher, &inside_topic, "caf\u{fffd}.txt");
    let late_path = late["path"].as_str().unwrap();
    let back = watcher
        .client
        .call(
            "files.rename",
            json!({"path": late_path, "name": "late.txt"}),
        )
        .unwrap()
        .unwrap();
    let back_path = back["path"].as_str().unwrap().to_string();
    assert!(named(&folder, LATIN1_FOLDER).join("late.txt").exists());
    assert_ne!(
        back_path,
        named(&folder, LATIN1_FOLDER)
            .join("late.txt")
            .to_string_lossy()
    );
}

#[test]
fn names_that_are_not_utf8_trash_and_come_back_exactly() {
    let tree = Tree::new("names-trash");
    let folder = tree.folder("Odd");
    let exact = named(&folder, LATIN1_FILE);
    fs::write(&exact, "bytes").unwrap();
    let core = tree.core_with_modules("files,trash", &[], &[]);
    let mut watcher = Watcher::new(&core, Role::Ctl);
    let topic = folder_topic("name", "hidden", "all", &folder);
    watcher.follow(&topic);
    watcher.follow(TRASH_ROWS);
    let file = listed(&mut watcher, &topic, "caf\u{fffd}.txt");
    let trashed = watcher
        .client
        .call("files.trash", json!({"paths": [file["path"]]}))
        .unwrap()
        .unwrap();
    assert_eq!(trashed["count"], 1);
    assert!(!exact.exists());
    let row = listed(&mut watcher, TRASH_ROWS, "caf\u{fffd}.txt");
    assert_eq!(row["original"], file["path"]);
    assert_eq!(row["trash_name"], "\0caf%E9.txt");
    let restored = watcher
        .client
        .call("files.untrash", json!({"undo": trashed["undo"]}))
        .unwrap()
        .unwrap();
    assert_eq!(restored["paths"][0], file["path"]);
    assert_eq!(fs::read_to_string(&exact).unwrap(), "bytes");
}

#[test]
fn names_that_are_not_utf8_copy_and_move_by_their_exact_bytes() {
    let tree = Tree::new("names-copy");
    let from = tree.folder("From");
    let into = tree.folder("Into");
    let moved_into = tree.folder("Moved");
    fs::write(named(&from, LATIN1_FILE), "copied").unwrap();
    let core = tree.core_with_modules("files,fileops", &[], &[]);
    let mut watcher = Watcher::new(&core, Role::Ctl);
    let topic = folder_topic("name", "hidden", "all", &from);
    watcher.follow(&topic);
    let file = listed(&mut watcher, &topic, "caf\u{fffd}.txt");
    watcher
        .client
        .call(
            "fileops.copy",
            json!({"sources": [file["path"]], "into": into}),
        )
        .unwrap()
        .unwrap();
    eventually(LONG_WAIT, || named(&into, LATIN1_FILE).exists());
    assert_eq!(
        fs::read_to_string(named(&into, LATIN1_FILE)).unwrap(),
        "copied"
    );
    watcher
        .client
        .call(
            "fileops.move",
            json!({"sources": [file["path"]], "into": moved_into}),
        )
        .unwrap()
        .unwrap();
    eventually(LONG_WAIT, || !named(&from, LATIN1_FILE).exists());
    assert_eq!(
        fs::read_to_string(named(&moved_into, LATIN1_FILE)).unwrap(),
        "copied"
    );
}

fn saved_as(watcher: &mut Watcher, app: &mut Client, folder: &Value, typed: &str) -> Value {
    let request = json!({"mode": "save", "app": {"name": "Notes"}, "title": "Save", "name": typed});
    let id = ask(app, typed, request);
    let rows = watcher.until("prompts", SHORT_WAIT, |rows| {
        rows.as_array().is_some_and(|rows| !rows.is_empty())
    });
    watcher
        .client
        .call(
            "prompt.answer",
            json!({"id": rows[0]["id"], "paths": [folder], "name": typed}),
        )
        .unwrap()
        .unwrap();
    watcher.until("prompts", SHORT_WAIT, |rows| {
        rows.as_array().is_some_and(Vec::is_empty)
    });
    app.reply(&id).unwrap().unwrap()["paths"][0].clone()
}

#[test]
fn a_typed_save_name_in_a_folder_that_is_not_utf8_is_never_decoded() {
    let tree = Tree::new("names-save");
    let parent = tree.folder("Odd");
    let folder = named(&parent, LATIN1_FOLDER);
    fs::create_dir(&folder).unwrap();
    let core = tree.core(&[]);
    let mut watcher = Watcher::new(&core, Role::Ui);
    let mut app = core.client(Role::Ctl);
    let topic = folder_topic("name", "hidden", "all", &parent);
    watcher.follow(&topic);
    watcher.follow("prompts");
    let shown = listed(&mut watcher, &topic, "d\u{fffd}j\u{fffd}");
    let folder_path = shown["path"].as_str().unwrap();
    for (typed, spelled) in [("My%20File.pdf", "My%2520File.pdf"), ("..%2Fx", "..%252Fx")] {
        assert_eq!(
            saved_as(&mut watcher, &mut app, &shown["path"], typed),
            json!(format!("{folder_path}/{spelled}")),
            "{typed}"
        );
    }
}

#[test]
fn a_typed_path_with_a_shown_name_that_is_not_utf8_jumps_to_its_exact_folder() {
    let tree = Tree::new("names-jump");
    let parent = tree.folder("Odd");
    fs::create_dir(named(&parent, LATIN1_FOLDER)).unwrap();
    let core = tree.core(&[]);
    let mut watcher = Watcher::new(&core, Role::Ctl);
    let topic = folder_topic("name", "hidden", "all", &parent);
    watcher.follow(&topic);
    let folder = listed(&mut watcher, &topic, "d\u{fffd}j\u{fffd}");
    let typed = format!("{}/d\u{fffd}j\u{fffd}/", parent.display());
    let resolved = watcher
        .client
        .call("files.resolve", json!({"text": typed}))
        .unwrap()
        .unwrap();
    assert_eq!(resolved["folder"], folder["path"]);
    let partly = format!("{}/d\u{fffd}", parent.display());
    let suggested = watcher
        .client
        .call("files.resolve", json!({"text": partly}))
        .unwrap()
        .unwrap();
    assert_eq!(suggested["folders"][0]["path"], folder["path"]);
}

fn resolved(watcher: &mut Watcher, ask: Value) -> Value {
    watcher.client.call("files.resolve", ask).unwrap().unwrap()
}

#[test]
fn a_shown_name_two_folders_share_never_picks_one_of_them() {
    let tree = Tree::new("names-twins");
    let parent = tree.folder("Twins");
    fs::create_dir(named(&parent, b"caf\xe9")).unwrap();
    fs::create_dir(named(&parent, b"caf\xe8")).unwrap();
    fs::create_dir(named(&parent, b"caf\xe8").join("inner")).unwrap();
    fs::create_dir(named(&parent, b"x\xe9")).unwrap();
    fs::create_dir(parent.join("x\u{fffd}")).unwrap();
    let core = tree.core(&[]);
    let mut watcher = Watcher::new(&core, Role::Ctl);
    let parent_path = json!(parent.to_str().unwrap());
    for shown in ["caf\u{fffd}", "CAF\u{fffd}", "x\u{fffd}"] {
        for typed in [
            format!("{}/{shown}", parent.display()),
            format!("{}/{shown}/", parent.display()),
        ] {
            let answer = resolved(&mut watcher, json!({"text": typed}));
            assert_eq!(answer["target"], Value::Null, "{typed}");
            assert_eq!(answer["folder"], parent_path, "{typed}");
        }
    }
    let suggested = resolved(
        &mut watcher,
        json!({"text": format!("{}/caf", parent.display())}),
    );
    let picks = suggested["folders"].as_array().unwrap();
    assert_eq!(picks.len(), 2);
    let mut inner_found = 0;
    for pick in picks {
        let kept = resolved(&mut watcher, json!({"under": pick["path"], "text": ""}));
        assert_eq!(kept["folder"], pick["path"]);
        assert_eq!(kept["target"], pick["path"]);
        let inner = resolved(
            &mut watcher,
            json!({"under": pick["path"], "text": "inner"}),
        );
        assert_eq!(inner["folder"], pick["path"]);
        inner_found += usize::from(!inner["target"].is_null());
    }
    assert_eq!(inner_found, 1);
}

#[test]
fn a_refused_pick_in_a_folder_that_is_not_utf8_names_it_by_its_wire_path() {
    use std::os::unix::fs::PermissionsExt;
    let tree = Tree::new("names-refused");
    let parent = tree.folder("Odd");
    let folder = named(&parent, LATIN1_FOLDER);
    fs::create_dir(&folder).unwrap();
    let core = tree.core(&[]);
    let mut watcher = Watcher::new(&core, Role::Ui);
    let mut app = core.client(Role::Ctl);
    let topic = folder_topic("name", "hidden", "all", &parent);
    watcher.follow(&topic);
    watcher.follow("prompts");
    let shown = listed(&mut watcher, &topic, "d\u{fffd}j\u{fffd}");
    let gone = format!("{}/gone.png", shown["path"].as_str().unwrap());
    let _open = ask(
        &mut app,
        "open-gone",
        json!({"mode": "open", "app": {"name": "Paint"}, "title": "Open"}),
    );
    let rows = watcher.until("prompts", SHORT_WAIT, |rows| {
        rows.as_array().is_some_and(|rows| !rows.is_empty())
    });
    let missing = refusal(&mut watcher, json!({"id": rows[0]["id"], "paths": [gone]}));
    assert_eq!((missing.0.as_str(), missing.1), ("missing", json!(gone)));
    watcher
        .client
        .call("prompt.cancel", json!({"id": rows[0]["id"]}))
        .unwrap()
        .unwrap();
    watcher.until("prompts", SHORT_WAIT, |rows| {
        rows.as_array().is_some_and(Vec::is_empty)
    });
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
    let _save = ask(
        &mut app,
        "save-locked",
        json!({"mode": "save", "app": {"name": "Notes"}, "title": "Save"}),
    );
    let rows = watcher.until("prompts", SHORT_WAIT, |rows| {
        rows.as_array().is_some_and(|rows| !rows.is_empty())
    });
    let locked = refusal(
        &mut watcher,
        json!({"id": rows[0]["id"], "paths": [shown["path"]], "name": "a.txt"}),
    );
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        (locked.0.as_str(), locked.1),
        ("read_only", shown["path"].clone())
    );
}

fn refusal(watcher: &mut Watcher, answer: Value) -> (String, Value) {
    let refused = watcher
        .client
        .call("prompt.answer", answer)
        .unwrap()
        .unwrap_err();
    (refused.code, refused.detail.unwrap()["path"].clone())
}

#[test]
fn a_typed_name_that_is_not_utf8_says_whether_it_is_a_folder() {
    let tree = Tree::new("names-target");
    let parent = tree.folder("Odd");
    fs::create_dir(named(&parent, LATIN1_FOLDER)).unwrap();
    fs::write(named(&parent, LATIN1_FILE), "").unwrap();
    let core = tree.core(&[]);
    let mut watcher = Watcher::new(&core, Role::Ctl);
    let topic = folder_topic("name", "hidden", "all", &parent);
    watcher.follow(&topic);
    let file = listed(&mut watcher, &topic, "caf\u{fffd}.txt");
    let folder = listed(&mut watcher, &topic, "d\u{fffd}j\u{fffd}");
    for (shown, row, is_folder) in [
        ("caf\u{fffd}.txt", &file, false),
        ("d\u{fffd}j\u{fffd}", &folder, true),
    ] {
        let answer = resolved(
            &mut watcher,
            json!({"text": format!("{}/{shown}", parent.display())}),
        );
        assert_eq!(
            (&answer["target"], &answer["target_is_folder"]),
            (&row["path"], &json!(is_folder)),
            "{shown}"
        );
    }
}
