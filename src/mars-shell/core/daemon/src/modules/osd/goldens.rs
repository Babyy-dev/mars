use std::time::Duration;

use serde_json::Value;
use serde_json::json;

use super::actions;
use super::actions::BacklightReading;
use super::actions::Device;
use super::actions::MuteChange;
use super::actions::World;
use crate::modules::display::Backlight;
use crate::modules::display::NightLightNow;

const GOLDENS: &str = include_str!("../../../../goldens/osd.jsonl");

struct Recorded {
    volume: f64,
    muted: bool,
    calls: Vec<Value>,
    shown: Vec<Value>,
    sounds: Vec<String>,
    backlight: Option<Backlight>,
    keyboard: Option<Backlight>,
    brightness_after_brightnessctl: i64,
    status: String,
    title: String,
    night_light: Option<NightLightNow>,
    night_light_looks: usize,
}

fn device_name(device: Device) -> &'static str {
    match device {
        Device::Sink => "sink",
        Device::Source => "source",
    }
}

impl World for Recorded {
    fn level(&mut self, _device: Device) -> (f64, bool) {
        (self.volume, self.muted)
    }
    fn loudest(&mut self, _device: Device) -> f64 {
        1.0
    }
    fn nudge(&mut self, device: Device, delta: f64) {
        self.calls
            .push(json!(["nudge", device_name(device), delta]));
        self.volume = (self.volume + delta).clamp(0.0, 1.0);
    }
    fn set_muted(&mut self, device: Device, change: MuteChange) {
        let muted = match change {
            MuteChange::Toggle => None,
            MuteChange::To(muted) => Some(muted),
        };
        self.calls
            .push(json!(["set_muted", device_name(device), muted]));
        self.muted = muted.unwrap_or(!self.muted);
    }
    fn backlight(&mut self) -> BacklightReading {
        self.backlight
            .clone()
            .map_or(BacklightReading::Missing, BacklightReading::Read)
    }
    fn keyboard_light(&mut self) -> BacklightReading {
        self.keyboard
            .clone()
            .map_or(BacklightReading::Missing, BacklightReading::Read)
    }
    fn brightnessctl(&mut self, args: &[String]) {
        let mut call = vec![Value::from("brightnessctl")];
        call.extend(args.iter().map(|a| Value::from(a.clone())));
        self.calls.push(Value::Array(call));
        if let Some(backlight) = &mut self.backlight {
            backlight.brightness = self.brightness_after_brightnessctl;
        }
    }
    fn player(&mut self, command: &str) {
        self.calls.push(json!([command]));
    }
    fn player_playing(&mut self) -> bool {
        self.calls.push(json!(["status"]));
        self.status == "Playing"
    }
    fn player_title(&mut self) -> String {
        self.calls
            .push(json!(["metadata", "--format", "{{title}}"]));
        format!("{}\n", self.title)
    }
    fn night_light(&mut self) -> Option<NightLightNow> {
        self.night_light_looks += 1;
        self.night_light.clone()
    }
    fn sleep(&mut self, _pause: Duration) {}
    fn show(&mut self, popup: Value) {
        self.shown.push(popup);
    }
    fn sound(&mut self, event: &str) {
        self.sounds.push(event.to_string());
    }
}

fn recorded_world(case: &Value) -> Recorded {
    Recorded {
        volume: case["vol"].as_f64().unwrap_or(0.0),
        muted: case["muted"].as_bool().unwrap_or(false),
        calls: Vec::new(),
        shown: Vec::new(),
        sounds: Vec::new(),
        backlight: case["device"].as_str().map(|name| Backlight {
            name: name.to_string(),
            brightness: case["now"].as_i64().unwrap(),
            max_brightness: case["top"].as_i64().unwrap(),
        }),
        keyboard: None,
        brightness_after_brightnessctl: case["after_run"].as_i64().unwrap_or(0),
        status: case["status"].as_str().unwrap_or("").to_string(),
        title: case["title"].as_str().unwrap_or("").to_string(),
        night_light: None,
        night_light_looks: 0,
    }
}

fn night_light_popup(state: &str, now: Option<NightLightNow>) -> (Vec<Value>, usize) {
    let mut world = recorded_world(&json!({}));
    world.night_light = now;
    actions::act(&["nightlight".to_string(), state.to_string()], &mut world);
    (world.shown, world.night_light_looks)
}

#[test]
fn the_night_lights_popup_says_until_when() {
    let on_until_sunrise = NightLightNow {
        on: true,
        stated: "On until sunrise (06:18)".into(),
    };
    assert_eq!(
        night_light_popup("on", Some(on_until_sunrise.clone())),
        (
            vec![json!({"kind": "message", "icon": "night-light-symbolic",
                        "text": "Night light", "off": false,
                        "detail": "On until sunrise (06:18)"})],
            1
        )
    );
    let (shown, looks) = night_light_popup("off", Some(on_until_sunrise));
    assert_eq!(
        shown,
        [json!({"kind": "message", "icon": "night-light-symbolic",
                "text": "Night light off", "off": true})],
        "the state file disagrees: no until"
    );
    assert_eq!(looks, 1, "the state file is read once");
    assert_eq!(
        night_light_popup("on", None).1,
        1,
        "no state file: no until"
    );
    assert!(night_light_popup("dim", None).0.is_empty());
}

#[test]
fn actions_against_their_python() {
    let mut cases = 0;
    let mut popups = 0;
    for line in GOLDENS.lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        if case["case"] == "percent" {
            continue;
        }
        assert!(case.get("raised").is_none(), "{case}");
        let args: Vec<String> = case["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap().to_string())
            .collect();
        let mut world = recorded_world(&case);
        actions::act(&args, &mut world);
        let got = world.shown.clone();
        assert_eq!(Value::Array(got.clone()), case["shows"], "{case}");
        if let Some(calls) = case.get("calls") {
            assert_eq!(Value::Array(world.calls.clone()), *calls, "{case}");
        }
        if let Some(after) = case.get("after") {
            assert_eq!(json!([world.volume, world.muted]), *after, "{case}");
        }
        cases += 1;
        popups += got.len();
    }
    assert!(cases > 1000 && popups > 800, "{cases} {popups}");
}

#[test]
fn the_launchers_brightness_percent_and_the_floor() {
    let mut cases = 0;
    for line in GOLDENS.lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        if case["case"] != "percent" {
            continue;
        }
        let level = case["level"].as_i64().unwrap();
        let top = case["top"].as_i64().unwrap();
        assert_eq!(
            json!(crate::modules::display::percent(level, top)),
            case["out"],
            "{case}"
        );
        if top > 0 {
            assert_eq!(
                json!(crate::modules::display::floor_of(top)),
                case["floor"],
                "{case}"
            );
        }
        cases += 1;
    }
    assert!(cases > 30, "{cases}");
}

#[test]
fn the_volume_sound_plays_only_when_a_step_moved_the_level() {
    let sounds_after = |volume: f64, muted: bool, step: &str| {
        let mut world = recorded_world(&json!({"vol": volume, "muted": muted}));
        actions::act(&["volume".to_string(), step.to_string()], &mut world);
        world.sounds
    };
    assert_eq!(sounds_after(0.5, false, "up"), ["audio-volume-change"]);
    assert_eq!(sounds_after(0.5, true, "-5"), ["audio-volume-change"]);
    assert!(sounds_after(1.0, false, "up").is_empty(), "at the top");
    assert!(sounds_after(0.0, false, "down").is_empty(), "at the bottom");
    assert!(sounds_after(0.5, false, "mute").is_empty());
}

fn keyboard_light_after(brightness: i64, top: i64, step: &str) -> (Vec<Value>, Vec<Value>) {
    let mut world = recorded_world(&json!({}));
    world.keyboard = Some(Backlight {
        name: "tpacpi::kbd_backlight".to_string(),
        brightness,
        max_brightness: top,
    });
    actions::act(&["kbd".to_string(), step.to_string()], &mut world);
    let shown = world.shown.iter().map(|p| p["value"].clone()).collect();
    (world.calls, shown)
}

fn keyboard_light_set_to(level: &str) -> Vec<Value> {
    vec![json!([
        "brightnessctl",
        "-q",
        "-d",
        "tpacpi::kbd_backlight",
        "set",
        level
    ])]
}

#[test]
fn keyboard_light_keys_step_once_and_cycle_through_off() {
    let after = |brightness, step| keyboard_light_after(brightness, 2, step);
    let set_to = keyboard_light_set_to;
    assert_eq!(after(1, "up"), (set_to("2"), vec![json!(1.0)]));
    assert_eq!(after(2, "up"), (Vec::new(), vec![json!(1.0)]), "at the top");
    assert_eq!(after(1, "down"), (set_to("0"), vec![json!(0.0)]));
    assert_eq!(
        after(0, "down"),
        (Vec::new(), vec![json!(0.0)]),
        "already off"
    );
    assert_eq!(after(1, "cycle"), (set_to("2"), vec![json!(1.0)]));
    assert_eq!(after(2, "cycle"), (set_to("0"), vec![json!(0.0)]));
}

#[test]
fn keyboard_lights_with_many_levels_step_five_percent() {
    let after = |brightness, step| keyboard_light_after(brightness, 255, step);
    let set_to = keyboard_light_set_to;
    assert_eq!(after(100, "up").0, set_to("113"));
    assert_eq!(after(100, "down").0, set_to("87"));
    assert_eq!(after(250, "up").0, set_to("255"), "stops at the top");
    assert_eq!(after(5, "down").0, set_to("0"), "stops at off");
    assert_eq!(
        after(250, "cycle").0,
        set_to("255"),
        "the brightest before off"
    );
    assert_eq!(after(255, "cycle").0, set_to("0"));
    assert_eq!(after(0, "cycle").0, set_to("13"));
}

#[test]
fn keyboard_light_refuses_other_steps() {
    let (calls, shown) = keyboard_light_after(1, 2, "+1");
    assert!(calls.is_empty() && shown.is_empty());
}

#[test]
fn keyboard_light_keys_do_nothing_without_a_keyboard_light() {
    let mut world = recorded_world(&json!({}));
    actions::act(&["kbd".to_string(), "up".to_string()], &mut world);
    assert!(world.calls.is_empty() && world.shown.is_empty());
}
