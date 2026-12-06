#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::thread;
use std::time::Duration;

use common::LONG_WAIT;
use common::eventually;
use common::link::DisplayRow;
use common::link::Fake;
use common::link::PlaceRow;
use common::link::PointerRow;
use common::link::State;
use common::screens::PANEL;
use common::screens::Screens;
use common::screens::arranged;
use common::screens::arrangement;
use common::screens::ask;
use common::screens::wait_for_things;
use mars_core_proto::Role;
use serde_json::Value;
use serde_json::json;

const TABLET: &str = "tablet-key";
const PHONE: &str = "phone-key";
const QUIET_FOR: Duration = Duration::from_millis(500);

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap()
}

fn row(key: &str, name: &str, route: &str, size: (u32, u32), rotation: u32) -> PointerRow {
    let (width, height) = size;
    (
        key.into(),
        name.into(),
        route.into(),
        width,
        height,
        rotation,
        0.0,
        0.0,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        "off".into(),
        if route == "cable" { "cable" } else { "wifi" }.into(),
    )
}

fn with_bluetooth(mut row: PointerRow, bluetooth: &str) -> PointerRow {
    row.11 = bluetooth.into();
    row
}

fn landscape_tablet() -> PointerRow {
    row(TABLET, "Tablet", "cable", (1400, 876), 0)
}

fn portrait_tablet() -> PointerRow {
    row(TABLET, "Tablet", "cable", (876, 1400), 90)
}

fn phone_row(route: &str) -> PointerRow {
    row(PHONE, "Phone", route, (412, 915), 0)
}

fn device(core: &common::Core, key: &str) -> Value {
    arrangement(core)["devices"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|device| device["id"] == key)
        .cloned()
        .unwrap_or(Value::Null)
}

fn rect(device: &Value) -> (i64, i64, i64, i64) {
    let number = |key: &str| device[key].as_i64().unwrap();
    (number("x"), number("y"), number("width"), number("height"))
}

fn last_placed(fake: &Fake) -> Option<Vec<PlaceRow>> {
    fake.placed().last().cloned()
}

struct Linked {
    screens: Screens,
    rt: tokio::runtime::Runtime,
    fake: Fake,
    core: common::Core,
}

fn linked(name: &str, pointers: Vec<PointerRow>) -> Linked {
    let screens = Screens::new(name, "laptop.json");
    let rt = runtime();
    let fake = rt.block_on(Fake::start(
        &screens.bus.address,
        State {
            pointers,
            ..State::default()
        },
    ));
    let core = screens.core("arrangement", &[], &[]);
    wait_for_things(&core, 1);
    eventually(LONG_WAIT, || !device(&core, TABLET).is_null());
    Linked {
        screens,
        rt,
        fake,
        core,
    }
}

fn near(shown: f64, wanted: f64) -> bool {
    (shown - wanted).abs() < 0.5
}

#[test]
fn a_linked_tablet_sits_beside_the_screen_and_turns() {
    let Linked {
        screens,
        rt,
        fake,
        core,
    } = linked("devices", vec![landscape_tablet()]);

    let tablet = device(&core, TABLET);
    assert_eq!(rect(&tablet), (1800, 1125 - 876, 1400, 876));
    assert_eq!(tablet["route"], "cable");
    assert_eq!(tablet["link"], "cable");
    assert_eq!(tablet["beside"], json!({"kind": "screen", "id": PANEL}));
    assert_eq!(tablet["pointer"], true);
    assert_eq!(tablet["screen"]["rotation"], 0);
    eventually(LONG_WAIT, || {
        last_placed(&fake) == Some(vec![(TABLET.into(), 1800, 249, 1400, 876)])
    });
    assert!(arranged(&screens).contains("[devices.tablet-key]\nname = \"Tablet\""));

    rt.block_on(fake.set_pointers(vec![portrait_tablet()]));
    eventually(LONG_WAIT, || {
        device(&core, TABLET)["screen"]["rotation"] == 90
    });
    assert_eq!(rect(&device(&core, TABLET)), (1800, 249, 876, 1400));
    assert_eq!(
        device(&core, TABLET)["screen"],
        json!({"width": 876, "height": 1400, "rotation": 90, "shape": {
            "width_mm": null, "height_mm": null, "corners": null, "cutouts": [], "folds": []}})
    );
    eventually(LONG_WAIT, || {
        last_placed(&fake) == Some(vec![(TABLET.into(), 1800, 249, 876, 1400)])
    });

    rt.block_on(fake.set_pointers(vec![portrait_tablet(), phone_row("")]));
    eventually(LONG_WAIT, || !device(&core, PHONE).is_null());
    assert_eq!(device(&core, PHONE)["route"], "");
    assert_eq!(device(&core, PHONE)["link"], "wifi");
    let mut direct = phone_row("");
    direct.12 = "wifi_direct".into();
    rt.block_on(fake.set_pointers(vec![portrait_tablet(), direct]));
    eventually(LONG_WAIT, || device(&core, PHONE)["link"] == "wifi_direct");
    rt.block_on(fake.set_pointers(vec![portrait_tablet()]));
    eventually(LONG_WAIT, || device(&core, PHONE).is_null());
    assert!(arranged(&screens).contains("[devices.phone-key]"));
}

#[test]
fn a_dropped_tablet_keeps_its_spot_and_its_switch() {
    let Linked {
        screens,
        rt,
        fake,
        core,
    } = linked("devices-drop", vec![portrait_tablet()]);
    let mut ui = core.client(Role::Ui);
    ask(
        &mut ui,
        "arrangement.place",
        json!({"id": TABLET, "x": 200, "y": 1200}),
    )
    .unwrap();
    assert_eq!(rect(&device(&core, TABLET)), (200, 1125, 876, 1400));
    assert!(arranged(&screens).contains("side = \"bottom\"\nalong = 200\n"));

    rt.block_on(fake.set_pointers(vec![portrait_tablet(), phone_row("bluetooth")]));
    eventually(LONG_WAIT, || !device(&core, PHONE).is_null());
    let (phone, tablet) = (device(&core, PHONE), device(&core, TABLET));
    assert_eq!(
        (&phone["link"], &phone["route"]),
        (&json!("wifi"), &json!("bluetooth"))
    );
    assert_eq!(rect(&tablet), (200, 1125, 876, 1400));
    let (x, y, width, height) = rect(&phone);
    assert!(
        x >= 200 + 876 || y + height <= 1125 || x + width <= 200,
        "{phone}"
    );

    ask(
        &mut ui,
        "arrangement.device",
        json!({"id": TABLET, "pointer": false}),
    )
    .unwrap();
    assert_eq!(device(&core, TABLET)["pointer"], false);
    eventually(LONG_WAIT, || {
        last_placed(&fake).is_some_and(|rows| rows.len() == 1 && rows[0].0 == PHONE)
    });
    assert!(arranged(&screens).contains("pointer = false"));

    for (verb, args, error) in [
        (
            "arrangement.device",
            json!({"id": "nobody", "pointer": true}),
            "unknown_thing",
        ),
        ("arrangement.device", json!({"id": TABLET}), "bad_request"),
        (
            "arrangement.place",
            json!({"id": "nobody", "x": 0, "y": 0}),
            "unknown_thing",
        ),
    ] {
        assert_eq!(ask(&mut ui, verb, args), Err(error.into()), "{verb}");
    }
}

#[test]
fn a_new_mars_link_is_told_the_places_again() {
    let screens = Screens::new("devices-owner", "laptop.json");
    let rt = runtime();
    let state = State {
        pointers: vec![landscape_tablet()],
        ..State::default()
    };
    let fake = rt.block_on(Fake::start(&screens.bus.address, state.clone()));
    let core = screens.core("arrangement", &[], &[]);
    eventually(LONG_WAIT, || {
        last_placed(&fake).is_some_and(|rows| !rows.is_empty())
    });

    drop(rt.block_on(async { fake.conn.close().await }));
    eventually(LONG_WAIT, || device(&core, TABLET).is_null());
    let again = rt.block_on(Fake::start(&screens.bus.address, state));
    eventually(LONG_WAIT, || {
        last_placed(&again) == Some(vec![(TABLET.into(), 1800, 249, 1400, 876)])
    });
    assert_eq!(rect(&device(&core, TABLET)), (1800, 249, 1400, 876));
}

#[test]
fn an_observing_core_shows_devices_and_tells_mars_link_nothing() {
    let screens = Screens::new("devices-observe", "laptop.json");
    let rt = runtime();
    let fake = rt.block_on(Fake::start(
        &screens.bus.address,
        State {
            pointers: vec![landscape_tablet()],
            ..State::default()
        },
    ));
    let core = screens.core("arrangement", &["--observe"], &[]);
    eventually(LONG_WAIT, || !device(&core, TABLET).is_null());
    let mut ui = core.client(Role::Ui);
    for (verb, args) in [
        (
            "arrangement.place",
            json!({"id": TABLET, "x": 0, "y": 1200}),
        ),
        (
            "arrangement.device",
            json!({"id": TABLET, "pointer": false}),
        ),
    ] {
        assert_eq!(ask(&mut ui, verb, args), Err("denied".into()), "{verb}");
    }
    thread::sleep(QUIET_FOR);
    assert!(fake.placed().is_empty());
    assert_eq!(arranged(&screens), "");
}

#[test]
fn a_tablet_with_its_millimetres_takes_its_real_size_and_shape() {
    let mut tablet = landscape_tablet();
    (tablet.6, tablet.7) = (267.0, 167.0);
    tablet.8 = vec![20, 20, 20, 20];
    tablet.9 = vec![(690, 0, 710, 10)];
    tablet.10 = vec![("vertical".into(), 700, 0, 701, 876, "half_opened".into())];
    let Linked {
        screens: _screens,
        rt: _rt,
        fake,
        core,
    } = linked("devices-shape", vec![tablet]);
    let panel_px_per_mm = 1800_f64.hypot(1125.0) / 300_f64.hypot(190.0);
    let side = |millimetres: f64| (millimetres * panel_px_per_mm).round();
    let shown = device(&core, TABLET);
    let size_of = |key: &str| shown[key].as_f64().unwrap();
    assert!(near(size_of("width"), side(267.0)), "{shown}");
    assert!(near(size_of("height"), side(167.0)), "{shown}");
    assert!(near(size_of("x"), 1800.0), "{shown}");
    assert!(near(size_of("y"), 1125.0 - side(167.0)), "{shown}");
    let shape = device(&core, TABLET)["screen"]["shape"].clone();
    assert_eq!(shape["width_mm"], 267.0);
    assert_eq!(
        shape["corners"],
        json!([20.0 / 876.0, 20.0 / 876.0, 20.0 / 876.0, 20.0 / 876.0])
    );
    assert_eq!(
        shape["cutouts"],
        json!([{"x": 690.0 / 1400.0, "y": 0.0, "w": 20.0 / 1400.0, "h": 10.0 / 876.0}])
    );
    assert_eq!(shape["folds"][0]["line"], "vertical");
    assert_eq!(shape["folds"][0]["state"], "half_opened");
    eventually(LONG_WAIT, || {
        last_placed(&fake).is_some_and(|rows| {
            rows.iter()
                .any(|(_, _, _, width, _)| near(f64::from(*width), side(267.0)))
        })
    });
}

fn display_row(state: &str, detail: &str) -> DisplayRow {
    (TABLET.into(), true, state.into(), detail.into())
}

#[test]
fn a_device_shows_what_mars_link_says_of_its_display() {
    let Linked {
        screens: _screens,
        rt,
        fake,
        core,
    } = linked("devices-display", vec![landscape_tablet(), phone_row("")]);
    let off = json!({"able": false, "state": "off", "detail": ""});
    assert_eq!(device(&core, TABLET)["display"], off);
    assert_eq!(device(&core, PHONE)["display"], off);

    rt.block_on(fake.set_displays(vec![display_row("off", "")]));
    eventually(LONG_WAIT, || {
        device(&core, TABLET)["display"]["able"] == true
    });
    assert_eq!(device(&core, PHONE)["display"], off);

    for (state, detail) in [
        ("starting", ""),
        ("on", ""),
        ("paused", ""),
        ("off", "The app was closed"),
    ] {
        rt.block_on(fake.set_displays(vec![display_row(state, detail)]));
        eventually(LONG_WAIT, || {
            device(&core, TABLET)["display"]
                == json!({"able": true, "state": state, "detail": detail})
        });
    }
}

#[test]
fn turning_a_display_on_asks_mars_link_and_carries_its_refusal() {
    let Linked {
        screens,
        rt,
        fake,
        core,
    } = linked("devices-display-ask", vec![landscape_tablet()]);
    let mut ui = core.client(Role::Ui);
    ask(
        &mut ui,
        "arrangement.display",
        json!({"id": TABLET, "on": true}),
    )
    .unwrap();
    ask(
        &mut ui,
        "arrangement.display",
        json!({"id": TABLET, "on": false}),
    )
    .unwrap();
    assert_eq!(
        fake.displayed(),
        vec![(TABLET.to_string(), true), (TABLET.to_string(), false)]
    );

    for (args, error) in [
        (json!({"id": "nobody", "on": true}), "unknown_thing"),
        (json!({"id": TABLET}), "bad_request"),
        (json!({"on": true}), "bad_request"),
    ] {
        assert_eq!(ask(&mut ui, "arrangement.display", args), Err(error.into()));
    }
    assert_eq!(fake.displayed().len(), 2);

    fake.state.lock().unwrap().refuse_display = Some("Its app can't be a display".into());
    assert_eq!(
        ask(
            &mut ui,
            "arrangement.display",
            json!({"id": TABLET, "on": true})
        ),
        Err("failed".into())
    );
    assert!(!arranged(&screens).contains("display"));
    drop(rt);
}

#[test]
fn an_older_mars_link_leaves_every_device_unable_to_be_a_display() {
    let screens = Screens::new("devices-display-old", "laptop.json");
    let rt = runtime();
    let fake = rt.block_on(Fake::start(
        &screens.bus.address,
        State {
            pointers: vec![landscape_tablet()],
            ..State::default()
        },
    ));
    let core = screens.core("arrangement", &[], &[]);
    eventually(LONG_WAIT, || !device(&core, TABLET).is_null());
    assert_eq!(device(&core, TABLET)["display"]["able"], false);
    assert_eq!(device(&core, TABLET)["display"]["state"], "off");
    drop(fake);
}

#[test]
fn an_observing_core_does_not_turn_displays_on() {
    let screens = Screens::new("devices-display-observe", "laptop.json");
    let rt = runtime();
    let fake = rt.block_on(Fake::start(
        &screens.bus.address,
        State {
            pointers: vec![landscape_tablet()],
            displays: Some(vec![display_row("off", "")]),
            ..State::default()
        },
    ));
    let core = screens.core("arrangement", &["--observe"], &[]);
    eventually(LONG_WAIT, || {
        device(&core, TABLET)["display"]["able"] == true
    });
    let mut ui = core.client(Role::Ui);
    assert_eq!(
        ask(
            &mut ui,
            "arrangement.display",
            json!({"id": TABLET, "on": true})
        ),
        Err("denied".into())
    );
    assert!(fake.displayed().is_empty());
}

fn note_of(core: &common::Core, key: &str) -> Value {
    device(core, key)["pointer_note"].clone()
}

#[test]
fn a_device_without_a_route_says_why_its_pointer_cannot_be_shared() {
    let Linked {
        screens: _screens,
        rt,
        fake,
        core,
    } = linked("devices-no-route", vec![landscape_tablet(), phone_row("")]);

    let tablet = device(&core, TABLET);
    assert_eq!(tablet["pointer_able"], true);
    assert_eq!(tablet["pointer_note"], "");
    assert_eq!(tablet["can_pair"], false);

    let phone = device(&core, PHONE);
    assert_eq!(phone["pointer_able"], false);
    assert_eq!(phone["pointer"], true);
    assert_eq!(phone["bluetooth"], "off");
    assert_eq!(phone["can_pair"], false);
    assert_eq!(
        phone["pointer_note"],
        "Plug in the cable to share the pointer"
    );

    rt.block_on(fake.set_pointers(vec![
        landscape_tablet(),
        with_bluetooth(phone_row(""), "unpaired"),
    ]));
    eventually(LONG_WAIT, || {
        device(&core, PHONE)["bluetooth"] == "unpaired"
    });
    assert_eq!(note_of(&core, PHONE), "Not paired over Bluetooth yet");
    assert_eq!(device(&core, PHONE)["can_pair"], true);

    rt.block_on(fake.set_pointers(vec![
        landscape_tablet(),
        with_bluetooth(phone_row(""), "paired"),
    ]));
    eventually(LONG_WAIT, || device(&core, PHONE)["bluetooth"] == "paired");
    assert_eq!(
        note_of(&core, PHONE),
        "Not connected: turn on Bluetooth on Phone or plug in the cable"
    );
    assert_eq!(device(&core, PHONE)["can_pair"], true);

    rt.block_on(fake.set_pointers(vec![
        landscape_tablet(),
        with_bluetooth(phone_row("bluetooth"), "reachable"),
    ]));
    eventually(LONG_WAIT, || device(&core, PHONE)["pointer_able"] == true);
    assert_eq!(note_of(&core, PHONE), "");
    assert_eq!(device(&core, PHONE)["can_pair"], false);
}

#[test]
fn pairing_over_bluetooth_asks_mars_link_and_waits_for_the_state_to_change() {
    let Linked {
        screens: _screens,
        rt,
        fake,
        core,
    } = linked(
        "devices-pair",
        vec![
            with_bluetooth(phone_row(""), "unpaired"),
            landscape_tablet(),
        ],
    );
    eventually(LONG_WAIT, || !device(&core, PHONE).is_null());
    fake.state.lock().unwrap().bluetooth_pairable = vec![PHONE.into()];
    let mut ui = core.client(Role::Ui);
    ask(&mut ui, "arrangement.pair_bluetooth", json!({"id": PHONE})).unwrap();
    assert_eq!(fake.bluetooth_asked(), vec![PHONE.to_string()]);
    assert_eq!(note_of(&core, PHONE), "Accept the request on Phone");
    assert_eq!(device(&core, PHONE)["pair_asked"], true);

    rt.block_on(fake.set_pointers(vec![
        with_bluetooth(phone_row(""), "unpaired"),
        landscape_tablet(),
    ]));
    thread::sleep(QUIET_FOR);
    assert_eq!(note_of(&core, PHONE), "Accept the request on Phone");

    rt.block_on(fake.set_pointers(vec![
        with_bluetooth(phone_row(""), "paired"),
        landscape_tablet(),
    ]));
    eventually(LONG_WAIT, || device(&core, PHONE)["pair_asked"] == false);
    assert_eq!(device(&core, PHONE)["can_pair"], true);

    for (args, error) in [
        (json!({"id": "nobody"}), "unknown_thing"),
        (json!({}), "bad_request"),
    ] {
        assert_eq!(
            ask(&mut ui, "arrangement.pair_bluetooth", args),
            Err(error.into())
        );
    }
    assert_eq!(fake.bluetooth_asked().len(), 1);

    fake.state.lock().unwrap().bluetooth_pairable.clear();
    assert_eq!(
        ask(&mut ui, "arrangement.pair_bluetooth", json!({"id": PHONE})),
        Err("unavailable".into())
    );
    assert_eq!(device(&core, PHONE)["pair_asked"], false);
}

#[test]
fn a_paired_device_can_be_allowed_to_play_its_sound_on_the_laptop() {
    let Linked {
        screens: _screens,
        rt: _rt,
        fake,
        core,
    } = linked(
        "devices-bluetooth-audio",
        vec![with_bluetooth(phone_row(""), "paired"), landscape_tablet()],
    );
    {
        let mut state = fake.state.lock().unwrap();
        state.bluetooth_audio = Some(Vec::new());
        state.bluetooth_audio_claimed = vec![PHONE.into()];
    }
    eventually(LONG_WAIT, || {
        device(&core, PHONE)["bluetooth_paired"] == true
    });
    assert_eq!(device(&core, PHONE)["bluetooth_audio"], false);
    assert_eq!(device(&core, TABLET)["bluetooth_paired"], false);

    let mut ui = core.client(Role::Ui);
    ask(
        &mut ui,
        "arrangement.device",
        json!({"id": PHONE, "bluetooth_audio": true}),
    )
    .unwrap();
    assert!(
        fake.calls()
            .contains(&format!("SetBluetoothAudio {PHONE} true"))
    );
    eventually(LONG_WAIT, || {
        device(&core, PHONE)["bluetooth_audio"] == true
    });

    ask(
        &mut ui,
        "arrangement.device",
        json!({"id": PHONE, "bluetooth_audio": false}),
    )
    .unwrap();
    eventually(LONG_WAIT, || {
        device(&core, PHONE)["bluetooth_audio"] == false
    });
}

#[test]
fn the_pointer_is_on_only_while_mars_link_shares_with_the_device_and_one_switch_sets_both() {
    let Linked {
        screens,
        rt,
        fake,
        core,
    } = linked("devices-pointer-sharing", vec![landscape_tablet()]);
    fake.state.lock().unwrap().pointer_withheld = Some(vec![TABLET.into()]);
    rt.block_on(fake.set_pointers(vec![landscape_tablet()]));
    eventually(LONG_WAIT, || device(&core, TABLET)["pointer"] == false);
    assert!(!arranged(&screens).contains("pointer = false"));

    let mut ui = core.client(Role::Ui);
    ask(
        &mut ui,
        "arrangement.device",
        json!({"id": TABLET, "pointer": true}),
    )
    .unwrap();
    assert!(
        fake.calls()
            .contains(&format!("SetPointerSharing {TABLET} true"))
    );
    eventually(LONG_WAIT, || device(&core, TABLET)["pointer"] == true);

    ask(
        &mut ui,
        "arrangement.device",
        json!({"id": TABLET, "pointer": false}),
    )
    .unwrap();
    assert!(
        fake.calls()
            .contains(&format!("SetPointerSharing {TABLET} false"))
    );
    assert_eq!(device(&core, TABLET)["pointer"], false);
    assert!(arranged(&screens).contains("pointer = false"));
}

#[test]
fn bluetooth_audio_is_refused_for_what_mars_link_has_no_bond_for() {
    let Linked {
        screens: _screens,
        rt: _rt,
        fake,
        core,
    } = linked(
        "devices-bluetooth-audio-refused",
        vec![with_bluetooth(phone_row(""), "paired"), landscape_tablet()],
    );
    fake.state.lock().unwrap().bluetooth_audio = Some(Vec::new());
    let mut ui = core.client(Role::Ui);
    assert_eq!(
        ask(
            &mut ui,
            "arrangement.device",
            json!({"id": TABLET, "bluetooth_audio": true}),
        ),
        Err("unavailable".into())
    );
    assert_eq!(
        ask(
            &mut ui,
            "arrangement.device",
            json!({"id": "nobody", "bluetooth_audio": true}),
        ),
        Err("unknown_thing".into())
    );
    assert_eq!(
        ask(&mut ui, "arrangement.device", json!({"id": PHONE})),
        Err("bad_request".into())
    );
}

#[test]
fn an_older_mars_link_without_bluetooth_audio_shows_the_field_off() {
    let Linked {
        screens: _screens,
        rt: _rt,
        fake: _fake,
        core,
    } = linked(
        "devices-bluetooth-audio-old",
        vec![with_bluetooth(phone_row(""), "paired"), landscape_tablet()],
    );
    eventually(LONG_WAIT, || {
        device(&core, PHONE)["bluetooth_paired"] == true
    });
    assert_eq!(device(&core, PHONE)["bluetooth_audio"], false);
}

#[test]
fn an_observing_core_does_not_pair_over_bluetooth() {
    let screens = Screens::new("devices-pair-observe", "laptop.json");
    let rt = runtime();
    let fake = rt.block_on(Fake::start(
        &screens.bus.address,
        State {
            pointers: vec![with_bluetooth(phone_row(""), "unpaired")],
            ..State::default()
        },
    ));
    let core = screens.core("arrangement", &["--observe"], &[]);
    eventually(LONG_WAIT, || !device(&core, PHONE).is_null());
    let mut ui = core.client(Role::Ui);
    assert_eq!(
        ask(&mut ui, "arrangement.pair_bluetooth", json!({"id": PHONE})),
        Err("denied".into())
    );
    assert!(fake.bluetooth_asked().is_empty());
}

#[test]
fn a_paired_device_that_is_away_keeps_its_last_known_screen() {
    let Linked {
        screens: _bus,
        rt,
        fake,
        core,
    } = linked("devices-away", vec![landscape_tablet()]);
    assert_eq!(arrangement(&core)["paired"], json!([]));
    let away = (
        412,
        915,
        0,
        70.0,
        155.0,
        vec![40, 40, 40, 40],
        vec![],
        vec![],
    );
    rt.block_on(fake.set_screens(vec![("away-key".into(), away)]));
    eventually(LONG_WAIT, || {
        arrangement(&core)["paired"][0]["id"] == "away-key"
    });
    let paired = arrangement(&core)["paired"][0].clone();
    assert_eq!(
        (
            &paired["screen"]["width"],
            &paired["screen"]["shape"]["height_mm"]
        ),
        (&json!(412), &json!(155.0))
    );
    assert_eq!(paired["face"], Value::Null);
    assert!(device(&core, "away-key").is_null());
}

fn phone_on_top_of_the_tablet(name: &str) -> Linked {
    let linked = linked(name, vec![landscape_tablet(), phone_row("cable")]);
    eventually(LONG_WAIT, || !device(&linked.core, PHONE).is_null());
    let mut ui = linked.core.client(Role::Ui);
    ask(
        &mut ui,
        "arrangement.place",
        json!({"id": PHONE, "x": 2000, "y": 249 - 915}),
    )
    .unwrap();
    linked
}

fn beside(device: &Value) -> (String, String) {
    let text = |key: &str| device["beside"][key].as_str().unwrap().to_string();
    (text("kind"), text("id"))
}

fn on(kind: &str, id: &str) -> (String, String) {
    (kind.into(), id.into())
}

#[test]
fn a_new_device_goes_right_of_the_rightmost_device_in_the_main_screens_row() {
    let Linked {
        screens,
        rt: _rt,
        fake: _fake,
        core,
    } = linked("chain-first", vec![landscape_tablet(), phone_row("cable")]);
    eventually(LONG_WAIT, || !device(&core, PHONE).is_null());
    let phone = device(&core, PHONE);
    assert_eq!(rect(&phone), (3200, 1125 - 915, 412, 915));
    assert_eq!(beside(&phone), on("device", TABLET));
    assert_eq!(beside(&device(&core, TABLET)), on("screen", PANEL));
    assert!(arranged(&screens).contains("beside_device = \"tablet-key\"\nside = \"right\""));
}

#[test]
fn a_device_dropped_on_another_hangs_on_it_and_moves_with_it() {
    let Linked {
        screens,
        rt: _rt,
        fake,
        core,
    } = phone_on_top_of_the_tablet("chain-drop");
    assert_eq!(rect(&device(&core, PHONE)), (2000, 249 - 915, 412, 915));
    assert_eq!(beside(&device(&core, PHONE)), on("device", TABLET));
    assert!(
        arranged(&screens).contains("beside_device = \"tablet-key\"\nside = \"top\"\nalong = 200")
    );

    let mut ui = core.client(Role::Ui);
    ask(
        &mut ui,
        "arrangement.place",
        json!({"id": TABLET, "x": 1800, "y": 0}),
    )
    .unwrap();
    assert_eq!(rect(&device(&core, TABLET)), (1800, 0, 1400, 876));
    assert_eq!(rect(&device(&core, PHONE)), (2000, -915, 412, 915));
    eventually(LONG_WAIT, || {
        last_placed(&fake).is_some_and(|rows| {
            rows.contains(&(TABLET.into(), 1800, 0, 1400, 876))
                && rows.contains(&(PHONE.into(), 2000, -915, 412, 915))
        })
    });
}

#[test]
fn a_device_is_never_dropped_on_what_hangs_on_it() {
    let Linked {
        screens,
        rt: _rt,
        fake: _fake,
        core,
    } = phone_on_top_of_the_tablet("chain-cycle");
    let mut ui = core.client(Role::Ui);
    ask(
        &mut ui,
        "arrangement.place",
        json!({"id": TABLET, "x": 2412, "y": 249 - 915}),
    )
    .unwrap();
    assert_eq!(beside(&device(&core, TABLET)), on("screen", PANEL));
    assert_eq!(beside(&device(&core, PHONE)), on("device", TABLET));
    assert!(!arranged(&screens).contains("beside_device = \"phone-key\""));
}

#[test]
fn a_device_whose_parent_is_away_takes_the_parents_place_for_now() {
    let Linked {
        screens,
        rt,
        fake,
        core,
    } = phone_on_top_of_the_tablet("chain-away");
    rt.block_on(fake.set_pointers(vec![phone_row("cable")]));
    eventually(LONG_WAIT, || device(&core, TABLET).is_null());
    let phone = device(&core, PHONE);
    assert_eq!(rect(&phone), (1800, 249, 412, 915));
    assert_eq!(beside(&phone), on("screen", PANEL));
    assert!(arranged(&screens).contains("beside_device = \"tablet-key\"\nside = \"top\""));

    rt.block_on(fake.set_pointers(vec![landscape_tablet(), phone_row("cable")]));
    eventually(LONG_WAIT, || !device(&core, TABLET).is_null());
    assert_eq!(rect(&device(&core, PHONE)), (2000, 249 - 915, 412, 915));
}

#[test]
fn a_device_reached_through_one_whose_pointer_is_off_says_so() {
    let Linked {
        screens: _screens,
        rt: _rt,
        fake,
        core,
    } = phone_on_top_of_the_tablet("chain-pointer");
    let mut ui = core.client(Role::Ui);
    assert_eq!(device(&core, PHONE)["pointer_able"], true);
    ask(
        &mut ui,
        "arrangement.device",
        json!({"id": TABLET, "pointer": false}),
    )
    .unwrap();
    let phone = device(&core, PHONE);
    assert_eq!(phone["pointer_able"], false);
    assert_eq!(
        phone["pointer_note"],
        "Reached through Tablet, whose pointer is off"
    );
    assert_eq!(phone["pointer"], true);
    assert_eq!(device(&core, TABLET)["pointer_note"], "");
    eventually(LONG_WAIT, || {
        last_placed(&fake) == Some(vec![(PHONE.into(), 2000, 249 - 915, 412, 915)])
    });

    ask(
        &mut ui,
        "arrangement.device",
        json!({"id": TABLET, "pointer": true}),
    )
    .unwrap();
    assert_eq!(device(&core, PHONE)["pointer_able"], true);
    assert_eq!(device(&core, PHONE)["pointer_note"], "");
}

#[test]
fn a_place_saved_before_chains_still_reads() {
    let screens = Screens::new("chain-old-file", "laptop.json");
    std::fs::create_dir_all(screens.root.join("config/mars")).unwrap();
    screens.write_config(
        "mars/arrangement.toml",
        &format!(
            "[devices.tablet-key]\nname = \"Tablet\"\nbeside = \"{PANEL}\"\nside = \"left\"\nalong = 100\npointer = true\n"
        ),
    );
    let rt = runtime();
    let _fake = rt.block_on(Fake::start(
        &screens.bus.address,
        State {
            pointers: vec![landscape_tablet()],
            ..State::default()
        },
    ));
    let core = screens.core("arrangement", &[], &[]);
    wait_for_things(&core, 1);
    eventually(LONG_WAIT, || !device(&core, TABLET).is_null());
    assert_eq!(rect(&device(&core, TABLET)), (-1400, 100, 1400, 876));
    assert_eq!(beside(&device(&core, TABLET)), on("screen", PANEL));
}
