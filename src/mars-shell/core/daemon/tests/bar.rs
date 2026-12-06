#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fs;
use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use common::{Core, eventually, snap};
use mars_core_proto::Role;
use serde_json::{Value, json};

const SIGNATURE: &str = "BAR";
const BOOK: &str = "\u{f405}";
const ROCKET: &str = "\u{f427}";
const FOLLOWS_WITHIN: Duration = Duration::from_secs(3);

type Requests = Arc<Mutex<Vec<String>>>;

fn config_home(name: &str) -> PathBuf {
    let home = std::env::temp_dir().join(format!("mars-core-bar-{}-{name}", std::process::id()));
    common::remove_dir_if_present(&home);
    fs::create_dir_all(&home).unwrap();
    home
}

fn core_in(config_home: &Path) -> Core {
    Core::start_with(
        &["--modules", "bar"],
        &[("XDG_CONFIG_HOME", config_home.to_str().unwrap())],
    )
}

fn saved_in(config_home: &Path) -> String {
    fs::read_to_string(config_home.join("mars/settings.toml")).unwrap_or_default()
}

fn save_in(config_home: &Path, settings: &str) {
    fs::create_dir_all(config_home.join("mars")).unwrap();
    fs::write(config_home.join("mars/settings.toml"), settings).unwrap();
}

#[test]
fn the_background_is_opaque_until_one_is_saved_and_is_read_back_at_start() {
    let home = config_home("saved");
    let mut core = core_in(&home);
    assert_eq!(snap(&core.socket(), "bar")["background"], "opaque");

    let mut ui = core.client(Role::Ui);
    ui.call("bar.set", json!({"background": "glass"}))
        .unwrap()
        .unwrap();
    assert_eq!(snap(&core.socket(), "bar")["background"], "glass");
    let saved = saved_in(&home);
    assert!(saved.contains("[bar]\nbackground = \"glass\"\n"), "{saved}");

    core.restart();
    assert_eq!(snap(&core.socket(), "bar")["background"], "glass");
    common::remove_dir_if_present(&home);
}

#[test]
fn only_a_named_background_is_taken() {
    let home = config_home("refused");
    let core = core_in(&home);
    let mut ui = core.client(Role::Ui);
    for wrong in [
        json!({}),
        json!({"background": "frosted"}),
        json!({"background": true}),
    ] {
        let refused = ui.call("bar.set", wrong.clone()).unwrap().unwrap_err();
        assert_eq!(refused.code, "bad_request", "{wrong}");
    }
    assert_eq!(snap(&core.socket(), "bar")["background"], "opaque");
    assert_eq!(saved_in(&home), "");
    common::remove_dir_if_present(&home);
}

#[test]
fn a_saved_background_the_shell_does_not_know_is_shown_as_opaque() {
    let home = config_home("unknown");
    save_in(&home, "[bar]\nbackground = \"frosted\"\n");
    let core = core_in(&home);
    assert_eq!(snap(&core.socket(), "bar")["background"], "opaque");
    common::remove_dir_if_present(&home);
}

#[test]
fn saving_a_background_keeps_the_other_settings() {
    let home = config_home("kept");
    save_in(&home, "[windows]\nspacing = \"roomy\"\n");
    let core = core_in(&home);
    let mut ui = core.client(Role::Ui);
    ui.call("bar.set", json!({"background": "islands"}))
        .unwrap()
        .unwrap();
    let saved = saved_in(&home);
    assert!(
        saved.contains("[windows]\nspacing = \"roomy\"\n"),
        "{saved}"
    );
    assert!(
        saved.contains("[bar]\nbackground = \"islands\"\n"),
        "{saved}"
    );
    common::remove_dir_if_present(&home);
}

fn answer_to(request: &str) -> String {
    match request {
        "j/workspaces" => json!([{"id": 1, "name": "1", "monitor": "eDP-1", "windows": 0}]),
        "j/monitors" => json!([{"name": "eDP-1", "focused": true, "x": 0, "y": 0,
                                "width": 2880, "height": 1800, "scale": 1.6,
                                "activeWorkspace": {"id": 1}}]),
        "j/activewindow" => json!({}),
        _ => return "ok".into(),
    }
    .to_string()
}

fn fake_hyprland(run: &Path) -> Requests {
    let dir = run.join("hypr").join(SIGNATURE);
    fs::create_dir_all(&dir).unwrap();
    let queries = UnixListener::bind(dir.join(".socket.sock")).unwrap();
    let events = UnixListener::bind(dir.join(".socket2.sock")).unwrap();
    let requests = Requests::default();
    let seen = Arc::clone(&requests);
    thread::spawn(move || {
        for mut stream in queries.incoming().flatten() {
            let mut buffer = [0u8; 1024];
            let read = stream.read(&mut buffer).unwrap_or(0);
            let request = String::from_utf8_lossy(&buffer[..read]).to_string();
            stream.write_all(answer_to(&request).as_bytes()).ok();
            seen.lock().unwrap().push(request);
        }
    });
    thread::spawn(move || {
        let kept_open: Vec<_> = events.incoming().flatten().collect();
        drop(kept_open);
    });
    requests
}

fn evals(requests: &Requests) -> Vec<String> {
    let requests = requests.lock().unwrap();
    requests
        .iter()
        .filter(|request| request.starts_with("eval"))
        .cloned()
        .collect()
}

fn labels(core: &Core) -> Vec<String> {
    let slots: Value = snap(&core.socket(), "hypr.bar/eDP-1");
    slots
        .as_array()
        .unwrap()
        .iter()
        .map(|slot| slot["label"].as_str().unwrap().to_string())
        .collect()
}

fn labels_become(core: &Core, wanted: &[&str]) {
    eventually(FOLLOWS_WITHIN, || labels(core) == wanted);
}

#[test]
fn the_bar_numbers_from_zero_or_one_and_keeps_the_zero_icon_across_a_switch() {
    let home = config_home("numbering");
    let run = home.join("run");
    let requests = fake_hyprland(&run);
    let core = Core::start_with(
        &["--modules", "bar,hypr"],
        &[
            ("XDG_CONFIG_HOME", home.to_str().unwrap()),
            ("XDG_RUNTIME_DIR", run.to_str().unwrap()),
            ("HYPRLAND_INSTANCE_SIGNATURE", SIGNATURE),
        ],
    );
    let state = snap(&core.socket(), "bar");
    assert_eq!(
        (&state["numbering"], &state["zero_icon"]),
        (&json!("from_zero"), &json!("book"))
    );
    assert!(
        state["zero_icons"].as_array().unwrap().len() >= 16,
        "{state}"
    );
    labels_become(&core, &[BOOK, "1", "2", "3", "4"]);

    let mut ui = core.client(Role::Ui);
    ui.call("bar.set", json!({"zero_icon": "rocket"}))
        .unwrap()
        .unwrap();
    labels_become(&core, &[ROCKET, "1", "2", "3", "4"]);
    assert!(evals(&requests).is_empty(), "an icon changes no keys");

    ui.call("bar.set", json!({"numbering": "from_one"}))
        .unwrap()
        .unwrap();
    labels_become(&core, &["1", "2", "3", "4", "5"]);
    assert_eq!(evals(&requests), ["eval mars_bind_workspace_keys()"]);

    ui.call("bar.set", json!({"numbering": "from_zero"}))
        .unwrap()
        .unwrap();
    labels_become(&core, &[ROCKET, "1", "2", "3", "4"]);
    let saved = saved_in(&home);
    assert!(
        saved.contains("[bar]\nzero_icon = \"rocket\"\nnumbering = \"from_zero\"\n"),
        "{saved}"
    );
    drop(core);
    common::remove_dir_if_present(&home);
}

#[test]
fn only_a_listed_numbering_or_zero_icon_is_taken() {
    let home = config_home("refused-numbering");
    let core = core_in(&home);
    let mut ui = core.client(Role::Ui);
    for wrong in [
        json!({"numbering": "from_two"}),
        json!({"numbering": 1}),
        json!({"zero_icon": "comet"}),
        json!({"zero_icon": "\u{f405}"}),
    ] {
        let refused = ui.call("bar.set", wrong.clone()).unwrap().unwrap_err();
        assert_eq!(refused.code, "bad_request", "{wrong}");
    }
    assert_eq!(saved_in(&home), "");
    common::remove_dir_if_present(&home);
}

#[test]
fn a_saved_zero_icon_the_shell_does_not_list_is_shown_as_the_book() {
    let home = config_home("unknown-icon");
    save_in(
        &home,
        "[bar]\nzero_icon = \"comet\"\nnumbering = \"from_two\"\n",
    );
    let core = core_in(&home);
    let state = snap(&core.socket(), "bar");
    assert_eq!(
        (&state["numbering"], &state["zero_icon"]),
        (&json!("from_zero"), &json!("book"))
    );
    common::remove_dir_if_present(&home);
}

#[test]
fn moving_the_workspaces_or_the_logo_moves_the_places_and_is_read_back_at_start() {
    let home = config_home("places");
    let mut core = core_in(&home);
    let state = snap(&core.socket(), "bar");
    assert_eq!(
        (&state["workspaces"], &state["logo"]),
        (&json!("middle"), &json!("left"))
    );
    assert_eq!(state["places"]["left"][0][0], "notifications");
    assert_eq!(state["places"]["middle"], json!([["workspaces"]]));

    let mut ui = core.client(Role::Ui);
    ui.call("bar.set", json!({"workspaces": "right"}))
        .unwrap()
        .unwrap();
    let state = snap(&core.socket(), "bar");
    assert_eq!(state["workspaces"], "right");
    assert_eq!(state["places"]["middle"], json!([]));
    assert_eq!(state["places"]["right"], json!([["workspaces"]]));
    assert_eq!(state["places"]["left"][0][0], "notifications");

    ui.call("bar.set", json!({"logo": "right"}))
        .unwrap()
        .unwrap();
    let state = snap(&core.socket(), "bar");
    assert_eq!(state["logo"], "right");
    assert_eq!(state["places"]["left"][0][0], "claude");
    assert_eq!(
        state["places"]["right"],
        json!([["workspaces"], ["notifications"]])
    );
    let saved = saved_in(&home);
    assert!(
        saved.contains("[bar]\nworkspaces = \"right\"\nlogo = \"right\"\n"),
        "{saved}"
    );

    core.restart();
    let state = snap(&core.socket(), "bar");
    assert_eq!(
        (&state["workspaces"], &state["logo"]),
        (&json!("right"), &json!("right"))
    );
    assert_eq!(
        state["places"]["right"],
        json!([["workspaces"], ["notifications"]])
    );
    common::remove_dir_if_present(&home);
}

#[test]
fn only_a_listed_place_for_the_workspaces_or_end_for_the_logo_is_taken() {
    let home = config_home("refused-places");
    let core = core_in(&home);
    let mut ui = core.client(Role::Ui);
    for wrong in [
        json!({"workspaces": "top"}),
        json!({"workspaces": 1}),
        json!({"logo": "middle"}),
        json!({"workspaces": "left", "logo": "middle"}),
    ] {
        let refused = ui.call("bar.set", wrong.clone()).unwrap().unwrap_err();
        assert_eq!(refused.code, "bad_request", "{wrong}");
    }
    let state = snap(&core.socket(), "bar");
    assert_eq!(
        (&state["workspaces"], &state["logo"]),
        (&json!("middle"), &json!("left"))
    );
    assert_eq!(saved_in(&home), "");
    common::remove_dir_if_present(&home);
}

const EVERY_ITEM: [&str; 13] = [
    "claude",
    "calendar",
    "media",
    "recording",
    "inbox",
    "fileops",
    "devices",
    "vpn",
    "wifi",
    "sound",
    "bluetooth",
    "cpu",
    "power",
];

#[test]
fn a_new_order_of_the_items_moves_the_places_and_is_read_back_at_start() {
    let home = config_home("order");
    let mut core = core_in(&home);
    let state = snap(&core.socket(), "bar");
    assert_eq!(
        state["items"],
        json!({"start": EVERY_ITEM[..3], "end": EVERY_ITEM[3..]})
    );
    assert_eq!(state["moved"], false);

    let start = ["power", "media"];
    let end: Vec<&str> = EVERY_ITEM
        .into_iter()
        .filter(|id| !start.contains(id))
        .collect();
    let mut ui = core.client(Role::Ui);
    ui.call("bar.set", json!({"items": {"start": start, "end": end}}))
        .unwrap()
        .unwrap();
    let state = snap(&core.socket(), "bar");
    assert_eq!(state["items"], json!({"start": start, "end": end}));
    assert_eq!(state["moved"], true);
    assert_eq!(
        state["places"]["left"],
        json!([["notifications", "power", "media"]])
    );
    assert_eq!(state["places"]["right"], json!([end]));
    let saved = saved_in(&home);
    assert!(
        saved.contains("[bar]\nstart = [\"power\", \"media\"]\n"),
        "{saved}"
    );
    assert!(
        saved.contains("\nend = [\"claude\", \"calendar\", "),
        "{saved}"
    );

    core.restart();
    let state = snap(&core.socket(), "bar");
    assert_eq!(state["items"], json!({"start": start, "end": end}));
    assert_eq!(state["moved"], true);
    common::remove_dir_if_present(&home);
}

#[test]
fn an_order_that_loses_or_repeats_an_item_is_refused_and_nothing_changes() {
    let home = config_home("refused-order");
    let core = core_in(&home);
    let mut ui = core.client(Role::Ui);
    for wrong in [
        json!({"items": {"start": [], "end": EVERY_ITEM[1..]}}),
        json!({"items": {"start": ["claude"], "end": EVERY_ITEM}}),
        json!({"items": {"start": ["comet"], "end": EVERY_ITEM}}),
        json!({"items": {"start": ["notifications"], "end": EVERY_ITEM}}),
        json!({"items": {"start": ["workspaces"], "end": EVERY_ITEM}}),
        json!({"items": {"end": EVERY_ITEM}}),
        json!({"items": {"start": [1], "end": EVERY_ITEM}}),
        json!({"items": EVERY_ITEM}),
        json!({"background": "glass", "items": {"start": [], "end": []}}),
    ] {
        let refused = ui.call("bar.set", wrong.clone()).unwrap().unwrap_err();
        assert_eq!(refused.code, "bad_request", "{wrong}");
    }
    let state = snap(&core.socket(), "bar");
    assert_eq!(
        state["items"],
        json!({"start": EVERY_ITEM[..3], "end": EVERY_ITEM[3..]})
    );
    assert_eq!(state["background"], "opaque");
    assert_eq!(saved_in(&home), "");
    common::remove_dir_if_present(&home);
}

#[test]
fn a_hand_edited_order_still_shows_every_item_once() {
    let home = config_home("hand-edited-order");
    save_in(
        &home,
        "[bar]\nstart = [\"wifi\", \"comet\", \"wifi\"]\nend = [\"media\", \"wifi\"]\n",
    );
    let core = core_in(&home);
    let state = snap(&core.socket(), "bar");
    assert_eq!(
        state["items"]["start"],
        json!(["wifi", "claude", "calendar"])
    );
    assert_eq!(state["items"]["end"][0], "media");
    assert_eq!(state["items"]["end"].as_array().unwrap().len(), 10);
    common::remove_dir_if_present(&home);
}

#[test]
fn resetting_the_places_brings_back_the_default_places_and_keeps_the_background() {
    let home = config_home("reset");
    let core = core_in(&home);
    let mut ui = core.client(Role::Ui);
    let default_places = snap(&core.socket(), "bar")["places"].clone();
    ui.call(
        "bar.set",
        json!({"background": "islands", "workspaces": "left", "logo": "right",
               "items": {"start": [], "end": EVERY_ITEM}}),
    )
    .unwrap()
    .unwrap();
    assert_eq!(snap(&core.socket(), "bar")["moved"], true);

    ui.call("bar.reset_places", json!({})).unwrap().unwrap();
    let state = snap(&core.socket(), "bar");
    assert_eq!(
        (&state["workspaces"], &state["logo"], &state["moved"]),
        (&json!("middle"), &json!("left"), &json!(false))
    );
    assert_eq!(state["places"], default_places);
    assert_eq!(state["background"], "islands");
    let saved = saved_in(&home);
    assert!(
        saved.contains("[bar]\nbackground = \"islands\"\n"),
        "{saved}"
    );
    for gone in ["workspaces", "logo", "start", "end"] {
        assert!(!saved.contains(&format!("{gone} =")), "{saved}");
    }
    common::remove_dir_if_present(&home);
}
