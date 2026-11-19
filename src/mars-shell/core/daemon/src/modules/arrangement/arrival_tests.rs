use serde_json::{Value, json};

use super::arrival::arrival;
use super::identity::{Connected, ScreenId};
use super::layout::Layout;
use super::layout_file::Remembered;
use super::monitors_lua::imported;
use super::output::{Mode, outputs_in};
use super::screen::Use;
use super::tests::{TODAYS_FILE, dell, desk_layout, fixture, fixture_answer, panel};

const SETUP_SH_DEFAULT: &str =
    "-- Per machine, not in git. mars-core rewrites this from Settings > Arrangement.
hl.monitor({ output = \"\", mode = \"preferred\", position = \"auto\", scale = \"auto\" })
";

fn with_a_projector_on(connector: &str) -> Connected {
    let mut answer = fixture_answer("laptop.json");
    answer.as_array_mut().unwrap().push(json!({
        "id": 1, "name": connector, "make": "Seiko Epson Corporation", "model": "EPSON PJ",
        "serial": "", "width": 1920, "height": 1080, "refreshRate": 60.0,
        "physicalWidth": 0, "physicalHeight": 0, "scale": 1.0, "disabled": false,
        "mirrorOf": "none", "availableModes": ["1920x1080@60.00Hz", "1280x720@60.00Hz"]
    }));
    Connected::of(outputs_in(&answer), &Layout::default())
}

fn projector() -> ScreenId {
    ScreenId("Seiko Epson Corporation EPSON PJ".into())
}

fn remembered_for(connected: &Connected, layout: &Layout) -> Remembered {
    let mut remembered = Remembered::default();
    remembered.keep(&connected.set_key(), layout);
    remembered
}

#[test]
fn a_remembered_layout_with_nothing_lit_gets_a_main_screen() {
    let mut layout = desk_layout();
    layout.screens.get_mut(&panel()).unwrap().use_as = Use::Off;
    layout.screens.get_mut(&dell()).unwrap().use_as = Use::Mirror;
    let connected = fixture("desk.json");
    let arrived = arrival(&mut remembered_for(&connected, &layout), &connected);
    assert_eq!(arrived.layout.screens[&dell()].use_as, Use::Main);
    let mains = arrived
        .layout
        .screens
        .values()
        .filter(|screen| screen.use_as == Use::Main)
        .count();
    assert_eq!(mains, 1);
}

#[test]
fn a_remembered_mode_the_screen_no_longer_offers_falls_back() {
    let mut layout = desk_layout();
    let monitor = layout.screens.get_mut(&dell()).unwrap();
    monitor.mode = "3840x2160@144.00".parse().unwrap();
    let connected = fixture("desk.json");
    let arrived = arrival(&mut remembered_for(&connected, &layout), &connected);
    assert_eq!(
        arrived.layout.screens[&dell()].mode.to_string(),
        "3840x2160@60.00"
    );
    layout.screens.get_mut(&dell()).unwrap().mode = "5120x2880@60.00".parse().unwrap();
    layout.screens.get_mut(&dell()).unwrap().scale = 1.75;
    let arrived = arrival(&mut remembered_for(&connected, &layout), &connected);
    let monitor = &arrived.layout.screens[&dell()];
    assert_eq!(monitor.mode.to_string(), "3840x2160@60.00");
    assert!(
        (monitor.scale - 1.5).abs() < 1e-9,
        "a scale with whole pixels again"
    );
}

#[test]
fn a_waiting_rule_meets_a_screen_that_cannot_show_its_mode() {
    let imported = imported(TODAYS_FILE, &fixture("laptop.json"));
    let mut remembered = Remembered {
        waiting: imported.waiting,
        ..Remembered::default()
    };
    remembered.keep(&fixture("laptop.json").set_key(), &imported.layout);
    let arrived = arrival(&mut remembered, &with_a_projector_on("DP-1"));
    let shown = &arrived.layout.screens[&projector()];
    assert_eq!(shown.use_as, Use::Mirror);
    assert_eq!(shown.mode.to_string(), "1920x1080@60.00");
    assert!((shown.scale - 1.0).abs() < 1e-9);
}

#[test]
fn setup_shs_default_file_imports_every_screen_as_it_comes() {
    let laptop = imported(SETUP_SH_DEFAULT, &fixture("laptop.json"));
    let screen = &laptop.layout.screens[&panel()];
    assert_eq!(screen.use_as, Use::Main);
    assert!((screen.scale - 1.6).abs() < 1e-9, "auto is the best scale");
    assert!(laptop.waiting.is_empty());
    let desk = imported(SETUP_SH_DEFAULT, &fixture("desk.json"));
    assert_eq!(desk.layout.screens[&dell()].use_as, Use::Extend);
    assert_eq!(
        desk.layout.screens[&dell()].mode.to_string(),
        "3840x2160@60.00"
    );
}

#[test]
fn a_connector_set_setup_sh_turned_off_stays_off_when_it_comes() {
    let text =
        format!("{SETUP_SH_DEFAULT}hl.monitor({{ output = \"HDMI-A-1\", disabled = true }})\n");
    let laptop = imported(&text, &fixture("laptop.json"));
    assert_eq!(laptop.waiting["HDMI-A-1"].use_as, Use::Off);
    let mut remembered = Remembered {
        waiting: laptop.waiting,
        ..Remembered::default()
    };
    remembered.keep(&fixture("laptop.json").set_key(), &laptop.layout);
    let arrived = arrival(&mut remembered, &with_a_projector_on("HDMI-A-1"));
    let shown = &arrived.layout.screens[&projector()];
    assert_eq!(shown.use_as, Use::Off);
    assert_eq!(
        shown.mode,
        Mode {
            resolution: "1920x1080".parse().unwrap(),
            rate: 60.0
        }
    );
    let connected_now = imported(&text, &with_a_projector_on("HDMI-A-1"));
    assert_eq!(connected_now.layout.screens[&projector()].use_as, Use::Off);
}

#[test]
fn a_turned_off_screen_that_reports_no_identity_keeps_its_saved_id() {
    let mut answer: Value = fixture_answer("desk.json");
    let monitor = &mut answer.as_array_mut().unwrap()[1];
    for key in ["make", "model", "serial"] {
        monitor[key] = json!("");
    }
    monitor["disabled"] = json!(true);
    let mut known = desk_layout();
    known.screens.get_mut(&dell()).unwrap().use_as = Use::Off;
    let connected = Connected::of(outputs_in(&answer), &known);
    assert_eq!(connected.screens[1].0, dell());
    answer.as_array_mut().unwrap()[1]["disabled"] = json!(false);
    let lit_again = Connected::of(outputs_in(&answer), &known);
    assert_eq!(
        lit_again.screens[1].0,
        ScreenId("DP-1".into()),
        "only a dark screen is matched"
    );
}
