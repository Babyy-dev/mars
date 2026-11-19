#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use common::Core;
use common::eventually;
use common::screens::DELL;
use common::screens::PANEL;
use common::screens::SOON;
use common::screens::Screens;
use common::screens::TODAYS_FILE;
use common::screens::arrangement;
use common::screens::ask;
use common::screens::fixture;
use common::screens::ready;
use common::screens::thing;
use common::screens::wait_for_things;
use mars_core_proto::Role;
use serde_json::json;

const QUIET_FOR: Duration = Duration::from_millis(1500);
const GOING_BACK_AGAIN: Duration = Duration::from_secs(4);

fn trying_marker(core: &Core) -> PathBuf {
    core.dir.join("mars-shell/arrangement-trying")
}

#[test]
fn under_a_shut_lid_the_last_lit_screen_cannot_go_dark() {
    let screens = Screens::new("dark", "desk.json");
    screens.set_lid("closed");
    let core = screens.core("arrangement", &[], &[]);
    wait_for_things(&core, 2);
    let mut ui = core.client(Role::Ui);
    let sent = screens.evals().len();
    assert_eq!(
        ask(
            &mut ui,
            "arrangement.use",
            json!({"id": DELL, "use": "off"})
        ),
        Err("last_screen".into())
    );
    assert_eq!(
        ask(&mut ui, "arrangement.main", json!({"id": DELL})),
        Ok(json!({}))
    );
    assert_eq!(
        ask(
            &mut ui,
            "arrangement.use",
            json!({"id": DELL, "use": "off"})
        ),
        Err("last_screen".into()),
        "nor as the main screen"
    );
    assert!(
        screens.evals()[sent..]
            .iter()
            .all(|code| !code.contains("disabled"))
    );
    assert!(arrangement(&core).get("trying").is_none());
}

#[test]
fn a_mirror_of_a_shut_panel_holds_no_notifications() {
    let screens = Screens::new("shutmirror", "desk.json");
    screens.write_config("hypr/monitors.lua", TODAYS_FILE);
    screens.set_lid("closed");
    let core = screens.core("arrangement", &[], &[]);
    let state = ready(&core, 2);
    assert_eq!(thing(&state, DELL)["use"], "mirror");
    assert_eq!(state["mirroring"], false);
}

#[test]
fn a_refused_risky_change_still_goes_back_and_shows_what_hyprland_has() {
    let screens = Screens::new("refused", "desk.json");
    let core = screens.core("arrangement", &[], &[]);
    wait_for_things(&core, 2);
    let mut ui = core.client(Role::Ui);
    screens.refuse_lines_with(Some("@30.00"));
    assert_eq!(
        ask(
            &mut ui,
            "arrangement.set",
            json!({"id": DELL, "rate": 30.0})
        ),
        Err("failed".into())
    );
    let state = arrangement(&core);
    assert_eq!(state["trying"]["left"], 10);
    assert_eq!(thing(&state, DELL)["rate"], 60.0, "Hyprland kept 60 Hz");
    assert!(trying_marker(&core).exists());
    screens.refuse_lines_with(None);
    ask(&mut ui, "arrangement.revert", json!({})).unwrap();
    assert!(arrangement(&core).get("trying").is_none());
    assert!(!trying_marker(&core).exists());
}

#[test]
fn going_back_that_fails_waits_at_zero_and_tries_again() {
    let screens = Screens::new("again", "desk.json");
    let core = screens.core("arrangement", &[], &[]);
    wait_for_things(&core, 2);
    let mut ui = core.client(Role::Ui);
    ask(
        &mut ui,
        "arrangement.use",
        json!({"id": DELL, "use": "off"}),
    )
    .unwrap();
    assert_eq!(screens.monitors()[1]["disabled"], true);
    screens.refuse_lines_with(Some("DP-1"));
    assert_eq!(
        ask(&mut ui, "arrangement.revert", json!({})),
        Err("failed".into())
    );
    let state = arrangement(&core);
    assert_eq!(state["trying"]["left"], 0);
    assert_eq!(thing(&state, DELL)["use"], "off", "what Hyprland shows");
    screens.refuse_lines_with(None);
    eventually(GOING_BACK_AGAIN, || {
        arrangement(&core).get("trying").is_none()
    });
    assert_eq!(thing(&arrangement(&core), DELL)["use"], "extend");
    assert_eq!(screens.monitors()[1]["disabled"], false);
}

#[test]
fn a_restart_sends_nothing_hyprland_already_has_and_mends_what_differs() {
    let screens = Screens::new("unsent", "desk.json");
    let mut core = screens.core("arrangement", &[], &[]);
    wait_for_things(&core, 2);
    eventually(SOON, || !screens.evals().is_empty());
    core.restart();
    wait_for_things(&core, 2);
    let sent = screens.evals().len();
    thread::sleep(QUIET_FOR);
    assert_eq!(screens.evals().len(), sent, "{:?}", screens.evals());

    let mut ui = core.client(Role::Ui);
    ask(
        &mut ui,
        "arrangement.use",
        json!({"id": DELL, "use": "off"}),
    )
    .unwrap();
    drop(ui);
    assert!(trying_marker(&core).exists());
    core.restart();
    wait_for_things(&core, 2);
    eventually(SOON, || screens.monitors()[1]["disabled"] == false);
    assert!(!trying_marker(&core).exists(), "no trial outlives core");
    let last = screens.evals().last().unwrap().clone();
    assert!(last.contains(r#"output = "DP-1""#), "{last}");
    assert!(
        last.contains(r#"position = "0x315""#),
        "the panel moved back too: {last}"
    );
}

#[test]
fn the_trying_marker_lives_as_long_as_the_trial() {
    let screens = Screens::new("marker", "desk.json");
    let core = screens.core("arrangement", &[], &[]);
    wait_for_things(&core, 2);
    let mut ui = core.client(Role::Ui);
    assert!(!trying_marker(&core).exists());
    ask(
        &mut ui,
        "arrangement.use",
        json!({"id": DELL, "use": "mirror"}),
    )
    .unwrap();
    assert!(trying_marker(&core).exists());
    ask(&mut ui, "arrangement.keep", json!({})).unwrap();
    assert!(!trying_marker(&core).exists());
}

#[test]
fn a_screen_moved_to_another_port_is_followed() {
    let screens = Screens::new("port", "desk.json");
    let core = screens.core("arrangement", &[], &[]);
    wait_for_things(&core, 2);
    let mut moved = fixture("desk.json");
    moved[1]["name"] = json!("HDMI-A-1");
    moved[1]["x"] = json!(4000);
    screens.connect_these(moved);
    eventually(SOON, || {
        thing(&arrangement(&core), DELL)["connector"] == "HDMI-A-1"
    });
    let last = screens.evals().last().unwrap().clone();
    assert!(last.contains(r#"output = "HDMI-A-1""#), "{last}");
}

#[test]
fn unreadable_files_are_kept_not_overwritten() {
    let screens = Screens::new("unreadable", "desk.json");
    let not_text = [0xff_u8, 0xfe, 0x00, 0x41];
    fs::create_dir_all(screens.root.join("config/mars")).unwrap();
    fs::write(screens.root.join("config/mars/arrangement.toml"), not_text).unwrap();
    fs::write(screens.root.join("config/hypr/monitors.lua"), not_text).unwrap();
    let core = screens.core("arrangement", &[], &[]);
    wait_for_things(&core, 2);
    eventually(SOON, || !screens.config("mars/arrangement.toml").is_empty());
    assert_eq!(
        fs::read(screens.root.join("config/mars/arrangement.toml.broken")).unwrap(),
        not_text
    );
    assert_eq!(
        fs::read(screens.root.join("config/hypr/monitors.lua")).unwrap(),
        not_text
    );
    let mut ui = core.client(Role::Ui);
    ask(
        &mut ui,
        "arrangement.place",
        json!({"id": DELL, "x": -2560, "y": 0}),
    )
    .unwrap();
    assert_eq!(
        fs::read(screens.root.join("config/hypr/monitors.lua")).unwrap(),
        not_text
    );
}

#[test]
fn a_place_far_beyond_any_screen_is_refused() {
    let screens = Screens::new("far", "desk.json");
    let core = screens.core("arrangement", &[], &[]);
    wait_for_things(&core, 2);
    let mut ui = core.client(Role::Ui);
    for (x, y) in [(2_147_483_000_i64, 0_i64), (0, -2_000_000)] {
        assert_eq!(
            ask(
                &mut ui,
                "arrangement.place",
                json!({"id": DELL, "x": x, "y": y})
            ),
            Err("bad_request".into())
        );
    }
    assert_eq!(thing(&arrangement(&core), PANEL)["use"], "main");
}
