#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fs;

use common::SHORT_WAIT;
use common::files::{Tree, Watcher, ask};
use mars_core_proto::Role;
use serde_json::{Value, json};

const PICTURES_ONLY: &str = r#"[{"name": "Pictures", "patterns": [{"mime": "image/*"}]}, {"name": "Text", "patterns": [{"glob": "*.TXT"}]}]"#;

fn first_pick(watcher: &mut Watcher) -> Value {
    let rows = watcher.until("prompts", SHORT_WAIT, |rows| {
        rows.as_array().is_some_and(|rows| !rows.is_empty())
    });
    rows[0].clone()
}

#[test]
fn an_answered_pick_replies_and_remembers_the_folder() {
    let tree = Tree::new("pick");
    let folder = tree.folder("Pictures/Cats");
    fs::write(folder.join("cat.png"), "x").unwrap();
    fs::write(folder.join("notes.txt"), "x").unwrap();
    let core = tree.core(&[]);
    let mut ui = Watcher::new(&core, Role::Ui);
    ui.follow("prompts");
    let mut app = core.client(Role::Ctl);
    let filters: Value = serde_json::from_str(PICTURES_ONLY).unwrap();
    let request = json!({"mode": "open", "app": {"name": "Paint", "icon": "paint"}, "key": "paint",
                     "title": "Open Image", "filters": filters, "folder": folder});
    let id = ask(&mut app, "pick1", request);
    let row = first_pick(&mut ui);
    assert_eq!(row["kind"], "files.pick");
    assert_eq!(row["app"]["name"], "Paint");
    assert_eq!(
        row["filters"],
        json!([{"name": "Pictures"}, {"name": "Text"}])
    );
    assert_eq!(row["filter"], 0);
    assert_eq!(row["folder"], json!(folder));
    assert_eq!(row["accept"], "Open");
    for (refused, code) in [
        (folder.join("notes.txt"), "filtered"),
        (folder.join("gone.png"), "missing"),
        (folder.clone(), "is_folder"),
    ] {
        let answer = json!({"id": row["id"], "paths": [refused]});
        let error = ui
            .client
            .call("prompt.answer", answer)
            .unwrap()
            .unwrap_err();
        assert_eq!(error.code, code, "{}", refused.display());
        assert_eq!(error.detail.unwrap()["path"], json!(refused));
    }
    ui.client
        .call("prompt.answer", json!({"id": row["id"], "paths": [folder.join("cat.png")], "width": 900, "height": 600}))
        .unwrap()
        .unwrap();
    let answer = app.reply(&id).unwrap().unwrap();
    assert_eq!(answer["paths"], json!([folder.join("cat.png")]));
    assert_eq!(answer["filter"], 0);
    ui.until("prompts", SHORT_WAIT, |rows| {
        rows.as_array().is_some_and(Vec::is_empty)
    });
    let id = ask(
        &mut app,
        "pick2",
        json!({"mode": "open", "app": {"name": "Paint"}, "key": "paint", "title": "Again"}),
    );
    let row = first_pick(&mut ui);
    assert_eq!(row["folder"], json!(folder));
    assert_eq!(row["width"], 900);
    ui.client
        .call("prompt.cancel", json!({"id": row["id"]}))
        .unwrap()
        .unwrap();
    assert_eq!(app.reply(&id).unwrap().unwrap_err().code, "canceled");
}

#[test]
fn a_save_needs_a_good_name_and_save_many_joins_the_names() {
    let tree = Tree::new("save");
    let folder = tree.folder("Documents");
    let core = tree.core(&[]);
    let mut ui = Watcher::new(&core, Role::Ui);
    ui.follow("prompts");
    let mut app = core.client(Role::Ctl);
    let id = ask(
        &mut app,
        "pick3",
        json!({"mode": "save", "app": {"id": "nothing.installed"}, "title": "Save", "name": "draft.txt", "accept": "_Save __as"}),
    );
    let row = first_pick(&mut ui);
    assert_eq!(row["name"], "draft.txt");
    assert_eq!(row["accept"], "Save _as");
    assert_eq!(row["app"]["name"], "nothing.installed");
    let bad = ui
        .client
        .call(
            "prompt.answer",
            json!({"id": row["id"], "paths": [folder], "name": ".."}),
        )
        .unwrap()
        .unwrap_err();
    assert_eq!(bad.code, "name_problem");
    assert_eq!(bad.detail.unwrap()["problem"], "dot");
    ui.client
        .call(
            "prompt.answer",
            json!({"id": row["id"], "paths": [folder], "name": "final.txt"}),
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        app.reply(&id).unwrap().unwrap()["paths"],
        json!([folder.join("final.txt")])
    );
    ui.until("prompts", SHORT_WAIT, |rows| {
        rows.as_array().is_some_and(Vec::is_empty)
    });
    let id = ask(
        &mut app,
        "pick4",
        json!({"mode": "save_many", "app": {"name": "Mail"}, "title": "Save All", "names": ["a.pdf", "b.pdf"], "accept": "  "}),
    );
    let row = first_pick(&mut ui);
    assert_eq!(row["accept"], "Save");
    ui.client
        .call("prompt.answer", json!({"id": row["id"], "paths": [folder]}))
        .unwrap()
        .unwrap();
    assert_eq!(
        app.reply(&id).unwrap().unwrap()["paths"],
        json!([folder.join("a.pdf"), folder.join("b.pdf")])
    );
}

#[test]
fn save_many_refuses_names_that_leave_the_folder() {
    let tree = Tree::new("save_names");
    let core = tree.core(&[]);
    let mut app = core.client(Role::Ctl);
    for names in [
        json!(["../.config/autostart/evil.desktop"]),
        json!(["/home/u/.bashrc"]),
        json!([".."]),
        json!(["a\u{0}b"]),
        json!([]),
    ] {
        let refused = app
            .call(
                "files.pick",
                json!({"mode": "save_many", "app": {"name": "Mail"}, "names": names}),
            )
            .unwrap()
            .unwrap_err();
        assert_eq!(refused.code, "bad_request", "{names}");
    }
}

#[test]
fn the_caller_can_take_its_pick_back() {
    let tree = Tree::new("pick-cancel");
    let core = tree.core(&[]);
    let mut ui = Watcher::new(&core, Role::Ui);
    ui.follow("prompts");
    let mut app = core.client(Role::Ctl);
    let id = ask(
        &mut app,
        "pick5",
        json!({"mode": "folder", "app": {"name": "X"}, "title": "Pick", "pick": "/req/1"}),
    );
    first_pick(&mut ui);
    let mut portal = core.client(Role::Ctl);
    portal
        .call("files.pick_cancel", json!({"pick": "/req/1"}))
        .unwrap()
        .unwrap();
    assert_eq!(app.reply(&id).unwrap().unwrap_err().code, "canceled");
    ui.until("prompts", SHORT_WAIT, |rows| {
        rows.as_array().is_some_and(Vec::is_empty)
    });
}

#[test]
fn with_no_ui_a_pick_gives_up() {
    let tree = Tree::new("no-ui");
    let core = tree.core(&[]);
    let mut app = core.client(Role::Ctl);
    let id = ask(
        &mut app,
        "pick6",
        json!({"mode": "open", "app": {"name": "X"}, "title": "Pick"}),
    );
    let answer = app.reply(&id).unwrap();
    assert_eq!(answer.unwrap_err().code, "unavailable");
    let id = ask(
        &mut app,
        "pick7",
        json!({"mode": "open", "app": {"name": "X"}, "title": "Pick again"}),
    );
    assert_eq!(app.reply(&id).unwrap().unwrap_err().code, "unavailable");
    let id = ask(
        &mut app,
        "pick8",
        json!({"mode": "sideways", "title": "Pick"}),
    );
    assert_eq!(app.reply(&id).unwrap().unwrap_err().code, "bad_request");
}

fn recent_names(watcher: &mut Watcher, topic: &str, newest: &str) -> Vec<String> {
    let state = watcher.until(topic, SHORT_WAIT, |state| {
        state["sections"][0]["kind"] == "recent"
            && state["sections"][0]["places"][0]["name"] == newest
    });
    state["sections"][0]["places"]
        .as_array()
        .unwrap()
        .iter()
        .map(|place| place["name"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn save_picks_list_the_folders_picks_were_answered_in() {
    let tree = Tree::new("recent-folders");
    let folders: Vec<_> = (0..7).map(|at| tree.folder(&format!("F{at}"))).collect();
    let core = tree.core(&[]);
    let mut ui = Watcher::new(&core, Role::Ui);
    ui.follow("prompts");
    let mut app = core.client(Role::Ctl);
    let mut save_in = |folder: &std::path::Path, at: usize| {
        let request =
            json!({"mode": "save", "app": {"name": "Notes"}, "title": "Save", "name": "a.txt"});
        let id = ask(&mut app, &format!("save{at}"), request);
        let row = first_pick(&mut ui);
        ui.client
            .call(
                "prompt.answer",
                json!({"id": row["id"], "paths": [folder], "name": "a.txt"}),
            )
            .unwrap()
            .unwrap();
        app.reply(&id).unwrap().unwrap();
        ui.until("prompts", SHORT_WAIT, |rows| {
            rows.as_array().is_some_and(Vec::is_empty)
        });
    };
    save_in(&folders[0], 0);
    let mut sidebar = Watcher::new(&core, Role::Ctl);
    sidebar.follow("files.places/save");
    sidebar.follow("files.places/open");
    assert_eq!(
        recent_names(&mut sidebar, "files.places/save", "F0"),
        ["F0"]
    );
    let open = sidebar.until("files.places/open", SHORT_WAIT, |state| {
        state.get("sections").is_some()
    });
    assert_ne!(open["sections"][0]["title"], "Recent");
    for (at, folder) in folders.iter().enumerate().skip(1) {
        save_in(folder, at);
    }
    assert_eq!(
        recent_names(&mut sidebar, "files.places/save", "F6"),
        ["F6", "F5", "F4", "F3", "F2"]
    );
    fs::remove_dir_all(&folders[6]).unwrap();
    save_in(&folders[2], 9);
    let state = sidebar.until("files.places/save", SHORT_WAIT, |state| {
        state["sections"][0]["places"][0]["name"] == "F2"
    });
    let names: Vec<&str> = state["sections"][0]["places"]
        .as_array()
        .unwrap()
        .iter()
        .map(|place| place["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["F2", "F5", "F4", "F3", "F1"]);
}
