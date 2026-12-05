use std::time::Duration;

use serde_json::Value;
use serde_json::json;

use crate::modules::display::Backlight;
use crate::modules::display::Direction;
use crate::modules::display::NightLightNow;
use crate::modules::display::Step;
use crate::modules::display::Stepped;
use crate::modules::display::keyboard_step;
use crate::modules::display::set_level_command;
use crate::modules::display::step_command;
use crate::util::py;

const SHARE_AT_TOP: f64 = 0.995;
const VOLUME_AT_BOTTOM: f64 = 0.005;
const PLAYER_STATUS_SETTLE: Duration = Duration::from_millis(50);
const PLAYER_TRACK_SETTLE: Duration = Duration::from_millis(300);
const MOST_LEVEL_STEPS_DRAWN: i64 = 12;
const VOLUME_SOUND: &str = "audio-volume-change";
const KEYBOARD_LIGHT_ICON: &str = "keyboard-brightness-symbolic";
const NIGHT_LIGHT_ICON: &str = "night-light-symbolic";

pub(super) const ACTIONS: [&str; 9] = [
    "volume",
    "mic",
    "brightness",
    "kbd",
    "player",
    "show",
    "switch",
    "level",
    "nightlight",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Device {
    Sink,
    Source,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum MuteChange {
    Toggle,
    To(bool),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Refused {
    WrongArguments,
    Unreadable,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum BacklightReading {
    Missing,
    Unreadable,
    Read(Backlight),
}

pub(super) trait World {
    fn level(&mut self, device: Device) -> (f64, bool);
    fn loudest(&mut self, device: Device) -> f64;
    fn nudge(&mut self, device: Device, delta: f64);
    fn set_muted(&mut self, device: Device, change: MuteChange);
    fn backlight(&mut self) -> BacklightReading;
    fn keyboard_light(&mut self) -> BacklightReading;
    fn brightnessctl(&mut self, args: &[String]);
    fn player(&mut self, command: &str);
    fn player_playing(&mut self) -> bool;
    fn player_title(&mut self) -> String;
    fn night_light(&mut self) -> Option<NightLightNow>;
    fn sleep(&mut self, pause: Duration);
    fn show(&mut self, popup: Value);
    fn sound(&mut self, event: &str);
}

fn volume(arg: &str, world: &mut dyn World) -> Result<(), Refused> {
    let (before, muted) = world.level(Device::Sink);
    let top = world.loudest(Device::Sink);
    let mut push = 0;
    if arg == "mute" {
        world.set_muted(Device::Sink, MuteChange::Toggle);
    } else {
        let step = Step::parse(arg).ok_or(Refused::WrongArguments)?;
        let up = step.direction == Direction::Up;
        if up && before >= SHARE_AT_TOP * top {
            push = 1;
        } else if !up && before <= VOLUME_AT_BOTTOM {
            push = -1;
        } else {
            let share = step.percent as f64 / 100.0;
            world.nudge(Device::Sink, if up { share } else { -share });
            world.sound(VOLUME_SOUND);
        }
        if up && muted {
            world.set_muted(Device::Sink, MuteChange::To(false));
        }
    }
    let (value, muted) = world.level(Device::Sink);
    let mut popup = json!({
        "kind": "level", "icon": "speaker", "value": value, "before": before, "muted": muted,
        "push": push, "number": true, "control": "volume",
    });
    if top > 1.0 {
        popup["top"] = json!(top);
    }
    world.show(popup);
    Ok(())
}

fn mic(world: &mut dyn World) {
    world.set_muted(Device::Source, MuteChange::Toggle);
    let (_, muted) = world.level(Device::Source);
    let text = if muted {
        "Microphone off"
    } else {
        "Microphone on"
    };
    world.show(switch("audio-input-microphone-symbolic", !muted, text));
}

fn brightness(arg: &str, world: &mut dyn World) -> Result<(), Refused> {
    let backlight = match world.backlight() {
        BacklightReading::Missing => return Ok(()),
        BacklightReading::Unreadable => return Err(Refused::Unreadable),
        BacklightReading::Read(backlight) => backlight,
    };
    let step = Step::parse(arg).ok_or(Refused::WrongArguments)?;
    let push = match step_command(&backlight, step) {
        Stepped::AtTop => 1,
        Stepped::AtFloor => -1,
        Stepped::Brightnessctl(args) => {
            world.brightnessctl(&args);
            0
        }
    };
    let Backlight {
        brightness: now,
        max_brightness: top,
        ..
    } = backlight;
    let BacklightReading::Read(after) = world.backlight() else {
        return Err(Refused::Unreadable);
    };
    if top == 0 {
        return Err(Refused::Unreadable);
    }
    world.show(json!({
        "kind": "level", "icon": "sun", "value": after.brightness as f64 / top as f64,
        "before": now as f64 / top as f64, "muted": false, "push": push, "number": true,
        "control": "brightness",
    }));
    Ok(())
}

fn keyboard_light(arg: &str, world: &mut dyn World) -> Result<(), Refused> {
    if !matches!(arg, "up" | "down" | "cycle") {
        return Err(Refused::WrongArguments);
    }
    let light = match world.keyboard_light() {
        BacklightReading::Missing => return Ok(()),
        BacklightReading::Unreadable => return Err(Refused::Unreadable),
        BacklightReading::Read(light) => light,
    };
    let top = light.max_brightness;
    if top == 0 {
        return Err(Refused::Unreadable);
    }
    let step = keyboard_step(top);
    let wanted = match arg {
        "down" => (light.brightness - step).max(0),
        "cycle" if light.brightness >= top => 0,
        _ => (light.brightness + step).min(top),
    };
    if wanted != light.brightness {
        world.brightnessctl(&set_level_command(&light.name, wanted));
    }
    world.show(level_popup(KEYBOARD_LIGHT_ICON, wanted, top));
    Ok(())
}

fn message(icon: &str, text: &str) -> Value {
    json!({"kind": "message", "icon": icon, "text": text})
}

fn switch(icon: &str, on: bool, text: &str) -> Value {
    json!({"kind": "message", "icon": icon, "text": text, "off": !on})
}

fn night_light(on: bool, world: &mut dyn World) {
    let popup = match world.night_light().filter(|now| now.on == on) {
        Some(now) => {
            let mut popup = switch(NIGHT_LIGHT_ICON, on, "Night light");
            popup["detail"] = json!(now.stated);
            popup
        }
        None if on => switch(NIGHT_LIGHT_ICON, on, "Night light on"),
        None => switch(NIGHT_LIGHT_ICON, on, "Night light off"),
    };
    world.show(popup);
}

fn player_title(world: &mut dyn World) -> String {
    py::strip(&world.player_title()).to_string()
}

fn play_pause(world: &mut dyn World) {
    world.sleep(PLAYER_STATUS_SETTLE);
    let playing = world.player_playing();
    let icon = if playing {
        "media-playback-start-symbolic"
    } else {
        "media-playback-pause-symbolic"
    };
    let title = player_title(world);
    let text = match (title.is_empty(), playing) {
        (false, _) => title.as_str(),
        (true, true) => "Playing",
        (true, false) => "Paused",
    };
    world.show(message(icon, text));
}

fn player(arg: &str, world: &mut dyn World) {
    world.player(arg);
    if arg == "play-pause" {
        play_pause(world);
        return;
    }
    let (icon, label) = match arg {
        "next" => ("media-skip-forward-symbolic", "Next"),
        "previous" => ("media-skip-backward-symbolic", "Previous"),
        other => ("media-playback-start-symbolic", other),
    };
    world.show(message(icon, label));
    world.sleep(PLAYER_TRACK_SETTLE);
    let title = player_title(world);
    if !title.is_empty() {
        world.show(message(icon, &title));
    }
}

fn level(icon: &str, n: &str, top: &str) -> Result<Value, Refused> {
    let number = |text: &str| py::int(text).ok_or(Refused::WrongArguments);
    Ok(level_popup(icon, number(n)?, number(top)?))
}

fn level_popup(icon: &str, n: i64, top: i64) -> Value {
    let top = 1.max(top);
    let steps = if top <= MOST_LEVEL_STEPS_DRAWN {
        top
    } else {
        0
    };
    json!({
        "kind": "level", "icon": icon, "value": n as f64 / top as f64, "before": null,
        "muted": false, "push": 0, "number": false, "steps": steps,
    })
}

#[must_use]
pub(super) fn changes_only_the_screen(name: &str) -> bool {
    matches!(name, "show" | "switch" | "level" | "nightlight")
}

pub(super) fn act(args: &[String], world: &mut dyn World) {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match words.as_slice() {
        ["volume", arg] => volume(arg, world),
        ["mic"] | ["mic", _] => {
            mic(world);
            Ok(())
        }
        ["brightness", arg] => brightness(arg, world),
        ["kbd", arg] => keyboard_light(arg, world),
        ["player", arg] => {
            player(arg, world);
            Ok(())
        }
        ["show", icon, text @ ..] => {
            world.show(message(icon, &text.join(" ")));
            Ok(())
        }
        ["switch", icon, state @ ("on" | "off"), text @ ..] => {
            world.show(switch(icon, *state == "on", &text.join(" ")));
            Ok(())
        }
        ["level", icon, n, top] => level(icon, n, top).map(|popup| world.show(popup)),
        ["nightlight", state @ ("on" | "off")] => {
            night_light(*state == "on", world);
            Ok(())
        }
        _ => Err(Refused::WrongArguments),
    };
    match done {
        Ok(()) => {}
        Err(Refused::WrongArguments) => {
            log::info!("osd: {}: refused (wrong arguments)", words.join(" "));
        }
        Err(Refused::Unreadable) => {
            log::warn!(
                "osd: {}: not done (the light's level couldn't be read)",
                words.join(" ")
            );
        }
    }
}
