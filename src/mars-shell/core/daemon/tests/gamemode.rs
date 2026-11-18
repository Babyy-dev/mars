#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::time::Duration;

use common::eventually;
use common::game::Desk;
use common::game::a_game;
use common::game::another_window;
use common::snap;
use mars_core_proto::Role;
use serde_json::Value;
use serde_json::json;

const SOON: Duration = Duration::from_secs(3);

#[test]
fn game_mode_follows_the_focus_onto_a_steam_game_and_off_it() {
    let desk = Desk::new("focus");
    let core = desk.core("hypr,gamemode", &[], &[]);
    let state = || snap(&core.socket(), "gamemode");
    eventually(SOON, || state()["on"] == false);

    desk.focus(a_game("Half-Life"));
    eventually(SOON, || state()["on"] == true);
    let playing = state();
    assert_eq!(playing["game"], "Half-Life");
    assert_eq!(playing["holds_notifications"], true);
    assert_eq!(playing["mutes_clicks"], true);
    assert_eq!(playing["performance"], false);

    desk.focus(a_game("Half-Life: paused"));
    eventually(SOON, || state()["game"] == "Half-Life: paused");

    desk.focus(another_window());
    eventually(SOON, || state()["on"] == false);
    let left = state();
    assert_eq!(left["game"], Value::Null);
    assert_eq!(left["holds_notifications"], false);
    assert_eq!(left["mutes_clicks"], false);
}

#[test]
fn a_switch_is_saved_takes_its_flag_down_and_is_read_back_at_start() {
    let desk = Desk::new("switches");
    let mut core = desk.core("hypr,gamemode", &[], &[]);
    desk.focus(a_game("Half-Life"));
    eventually(SOON, || snap(&core.socket(), "gamemode")["on"] == true);

    let mut ui = core.client(Role::Ui);
    ui.call(
        "gamemode.set",
        json!({"mute_clicks": false, "performance_on_battery": true, "render_scale": 0.5}),
    )
    .unwrap()
    .unwrap();
    let chosen = snap(&core.socket(), "gamemode");
    assert_eq!(chosen["mutes_clicks"], false);
    assert_eq!(chosen["performance"], true);
    assert_eq!(chosen["holds_notifications"], true);
    assert_eq!(chosen["choices"]["render_scale"], 0.5);
    let saved = desk.settings();
    assert!(saved.contains("[game_mode]"), "{saved}");
    assert!(saved.contains("mute_clicks = false"), "{saved}");

    for wrong in [json!({}), json!({"overlay": 1}), json!({"render_scale": 2})] {
        let refused = ui.call("gamemode.set", wrong).unwrap().unwrap_err();
        assert_eq!(refused.code, "bad_request");
    }
    drop(ui);

    core.restart();
    eventually(SOON, || snap(&core.socket(), "gamemode")["on"] == true);
    let again = snap(&core.socket(), "gamemode");
    assert_eq!(again["choices"]["mute_clicks"], false);
    assert_eq!(again["mutes_clicks"], false);
    assert_eq!(again["performance"], true);
}

#[test]
fn an_observing_core_shows_game_mode_and_saves_nothing() {
    let desk = Desk::new("observing");
    let core = desk.core("hypr,gamemode", &["--observe"], &[]);
    desk.focus(a_game("Half-Life"));
    eventually(SOON, || snap(&core.socket(), "gamemode")["on"] == true);

    let mut ui = core.client(Role::Ui);
    let refused = ui
        .call("gamemode.set", json!({"overlay": true}))
        .unwrap()
        .unwrap_err();
    assert_eq!(refused.code, "denied");
    assert_eq!(desk.settings(), "");
}
