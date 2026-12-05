#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fs;

use common::{Core, LONG_WAIT, eventually, snap};
use mars_core_proto::Role;
use serde_json::{Value, json};

#[test]
fn pane_widths_are_kept_in_panes_json_and_null_brings_the_default_back() {
    let mut core = Core::start(&["--modules", "setup"]);
    let mut ui = core.client(Role::Ui);
    for (key, value) in [
        ("panes.files.side", json!(260)),
        ("panes.inbox.side", json!(300)),
        ("media.lyrics_open", json!(true)),
    ] {
        ui.call("ui.pref.set", json!({"key": key, "value": value}))
            .unwrap()
            .unwrap();
    }
    let file = core.dir.join("state/mars/panes.json");
    let saved = || {
        fs::read_to_string(&file)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    };
    eventually(LONG_WAIT, || {
        saved() == Some(json!({"files.side": 260, "inbox.side": 300}))
    });

    ui.call(
        "ui.pref.set",
        json!({"key": "panes.inbox.side", "value": null}),
    )
    .unwrap()
    .unwrap();
    eventually(LONG_WAIT, || saved() == Some(json!({"files.side": 260})));

    drop(ui);
    core.restart();
    eventually(LONG_WAIT, || {
        snap(&core.socket(), "ui.prefs") == json!({"panes.files.side": 260})
    });
}
