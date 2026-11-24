#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fs;

use common::SHORT_WAIT;
use common::files::{Tree, Watcher, ask};
use mars_core_proto::Role;
use serde_json::json;

#[test]
fn a_save_over_an_existing_file_needs_replace() {
    let tree = Tree::new("save-replace");
    let folder = tree.folder("Documents");
    fs::write(folder.join("notes.txt"), "keep me").unwrap();
    fs::create_dir(folder.join("Drafts")).unwrap();
    let core = tree.core(&[]);
    let mut ui = Watcher::new(&core, Role::Ui);
    ui.follow("prompts");
    let mut app = core.client(Role::Ctl);
    let id = ask(
        &mut app,
        "save-over",
        json!({"mode": "save", "app": {"name": "Notes"}, "title": "Save", "name": "notes.txt"}),
    );
    let rows = ui.until("prompts", SHORT_WAIT, |rows| {
        rows.as_array().is_some_and(|rows| !rows.is_empty())
    });
    let row_id = rows[0]["id"].clone();
    let answer = |name: &str, replace: Option<bool>| {
        let mut answer = json!({"id": row_id, "paths": [folder], "name": name});
        if let Some(replace) = replace {
            answer["replace"] = json!(replace);
        }
        answer
    };
    for (name, replace, code) in [
        ("notes.txt", None, "exists"),
        ("notes.txt", Some(false), "exists"),
        ("Drafts", Some(true), "folder_clash"),
    ] {
        let refused = ui
            .client
            .call("prompt.answer", answer(name, replace))
            .unwrap()
            .unwrap_err();
        assert_eq!(refused.code, code, "{name} {replace:?}");
    }
    ui.client
        .call("prompt.answer", answer("notes.txt", Some(true)))
        .unwrap()
        .unwrap();
    assert_eq!(
        app.reply(&id).unwrap().unwrap()["paths"],
        json!([folder.join("notes.txt")])
    );
}

#[test]
fn saving_many_over_existing_files_needs_replace() {
    let tree = Tree::new("save-many-replace");
    let folder = tree.folder("Pictures");
    fs::write(folder.join("a.png"), "keep me").unwrap();
    fs::create_dir(folder.join("b.png")).unwrap();
    let core = tree.core(&[]);
    let mut ui = Watcher::new(&core, Role::Ui);
    ui.follow("prompts");
    let mut app = core.client(Role::Ctl);
    let id = ask(
        &mut app,
        "save-many-over",
        json!({"mode": "save_many", "app": {"name": "Gallery"}, "title": "Save", "names": ["a.png", "c.png"]}),
    );
    let rows = ui.until("prompts", SHORT_WAIT, |rows| {
        rows.as_array().is_some_and(|rows| !rows.is_empty())
    });
    let row_id = rows[0]["id"].clone();
    let refused = ui
        .client
        .call("prompt.answer", json!({"id": row_id, "paths": [folder]}))
        .unwrap()
        .unwrap_err();
    assert_eq!(refused.code, "exists");
    assert_eq!(refused.detail.unwrap()["names"], json!(["a.png"]));
    ui.client
        .call(
            "prompt.answer",
            json!({"id": row_id, "paths": [folder], "replace": true}),
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        app.reply(&id).unwrap().unwrap()["paths"],
        json!([folder.join("a.png"), folder.join("c.png")])
    );
}

#[test]
fn saving_many_never_replaces_a_folder() {
    let tree = Tree::new("save-many-folder");
    let folder = tree.folder("Pictures");
    fs::create_dir(folder.join("b.png")).unwrap();
    let core = tree.core(&[]);
    let mut ui = Watcher::new(&core, Role::Ui);
    ui.follow("prompts");
    let mut app = core.client(Role::Ctl);
    let _pick = ask(
        &mut app,
        "save-many-folder",
        json!({"mode": "save_many", "app": {"name": "Gallery"}, "title": "Save", "names": ["b.png"]}),
    );
    let rows = ui.until("prompts", SHORT_WAIT, |rows| {
        rows.as_array().is_some_and(|rows| !rows.is_empty())
    });
    let refused = ui
        .client
        .call(
            "prompt.answer",
            json!({"id": rows[0]["id"], "paths": [folder], "replace": true}),
        )
        .unwrap()
        .unwrap_err();
    assert_eq!(refused.code, "folder_clash");
}

#[cfg(unix)]
#[test]
fn a_link_to_a_folder_is_a_folder() {
    let tree = Tree::new("save-link-folder");
    let folder = tree.folder("Documents");
    fs::create_dir(folder.join("Real")).unwrap();
    std::os::unix::fs::symlink(folder.join("Real"), folder.join("Linked")).unwrap();
    let core = tree.core(&[]);
    let mut ui = Watcher::new(&core, Role::Ui);
    ui.follow("prompts");
    let mut app = core.client(Role::Ctl);
    let _pick = ask(
        &mut app,
        "save-link",
        json!({"mode": "save", "app": {"name": "Notes"}, "title": "Save", "name": "Linked"}),
    );
    let rows = ui.until("prompts", SHORT_WAIT, |rows| {
        rows.as_array().is_some_and(|rows| !rows.is_empty())
    });
    let check = ui
        .client
        .call(
            "files.check_name",
            json!({"folder": folder, "name": "Linked"}),
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        (&check["exists"], &check["is_folder"]),
        (&json!(true), &json!(true))
    );
    let refused = ui
        .client
        .call(
            "prompt.answer",
            json!({"id": rows[0]["id"], "paths": [folder], "name": "Linked", "replace": true}),
        )
        .unwrap()
        .unwrap_err();
    assert_eq!(refused.code, "folder_clash");
}

#[cfg(unix)]
#[test]
fn a_folder_that_takes_no_files_is_known_before_saving() {
    use std::os::unix::fs::PermissionsExt;
    let tree = Tree::new("save-read-only");
    let folder = tree.folder("Locked");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
    let core = tree.core(&[]);
    let mut ui = Watcher::new(&core, Role::Ui);
    ui.follow("prompts");
    let mut app = core.client(Role::Ctl);
    let _pick = ask(
        &mut app,
        "save-locked",
        json!({"mode": "save", "app": {"name": "Notes"}, "title": "Save", "name": "a.txt"}),
    );
    let rows = ui.until("prompts", SHORT_WAIT, |rows| {
        rows.as_array().is_some_and(|rows| !rows.is_empty())
    });
    let check = ui
        .client
        .call("files.check_name", json!({"folder": folder, "name": ""}))
        .unwrap()
        .unwrap();
    assert_eq!(check["writable"], json!(false));
    let refused = ui
        .client
        .call(
            "prompt.answer",
            json!({"id": rows[0]["id"], "paths": [folder], "name": "a.txt"}),
        )
        .unwrap()
        .unwrap_err();
    assert_eq!(refused.code, "read_only");
    assert_eq!(refused.detail.unwrap()["path"], json!(folder));
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn a_typed_path_saves_in_the_folder_it_names() {
    let tree = Tree::new("save-typed-path");
    let folder = tree.folder("Documents");
    let core = tree.core(&[]);
    let mut ui = Watcher::new(&core, Role::Ui);
    ui.follow("prompts");
    let mut app = core.client(Role::Ctl);
    let request = json!({"mode": "save", "app": {"name": "Notes"}, "key": "notes", "title": "Save",
                         "name": "draft.txt", "folder": folder});
    let id = ask(&mut app, "save-typed", request.clone());
    let rows = ui.until("prompts", SHORT_WAIT, |rows| {
        rows.as_array().is_some_and(|rows| !rows.is_empty())
    });
    let place = ui
        .client
        .call("files.resolve", json!({"under": folder, "text": "../"}))
        .unwrap()
        .unwrap();
    assert_eq!(
        (&place["folder"], &place["rest"]),
        (&json!(tree.home), &json!(""))
    );
    let check = ui
        .client
        .call(
            "files.check_name",
            json!({"folder": place["folder"], "name": "report.pdf"}),
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        (&check["problem"], &check["exists"], &check["writable"]),
        (&json!(null), &json!(false), &json!(true))
    );
    ui.client
        .call(
            "prompt.answer",
            json!({"id": rows[0]["id"], "paths": [place["folder"]], "name": "report.pdf"}),
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        app.reply(&id).unwrap().unwrap()["paths"],
        json!([tree.home.join("report.pdf")])
    );
    ui.until("prompts", SHORT_WAIT, |rows| {
        rows.as_array().is_some_and(Vec::is_empty)
    });
    let mut again = request;
    again.as_object_mut().unwrap().remove("folder");
    let _next = ask(&mut app, "save-typed-again", again);
    let rows = ui.until("prompts", SHORT_WAIT, |rows| {
        rows.as_array().is_some_and(|rows| !rows.is_empty())
    });
    assert_eq!(rows[0]["folder"], json!(tree.home));
}
