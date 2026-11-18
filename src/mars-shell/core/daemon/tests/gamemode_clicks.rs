#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fs;
use std::path::Path;
use std::time::Duration;

use common::Core;
use common::eventually;
use common::game::Desk;
use common::game::a_game;
use common::game::another_window;
use common::snap;
use mars_core_proto::Role;
use serde_json::json;

const SOON: Duration = Duration::from_secs(3);
const SOUND_THREAD: &str = "clicks";
const SAMPLE_RATE: u32 = 48_000;
const TICK_SAMPLES: u32 = 2_400;

fn tick_wav(path: &Path) {
    let data_bytes = TICK_SAMPLES * 2;
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2_u16.to_le_bytes());
    wav.extend_from_slice(&16_u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for sample in 0..TICK_SAMPLES {
        let value: i16 = if sample % 100 < 50 { 4000 } else { -4000 };
        wav.extend_from_slice(&value.to_le_bytes());
    }
    fs::write(path, wav).unwrap();
}

fn sound_thread_runs(core: &Core) -> bool {
    fs::read_dir(format!("/proc/{}/task", core.pid()))
        .unwrap()
        .filter_map(|task| fs::read_to_string(task.ok()?.path().join("comm")).ok())
        .any(|name| name.trim() == SOUND_THREAD)
}

fn gamemode_flag(core: &Core, flag: &str) -> bool {
    snap(&core.socket(), "gamemode")[flag] == true
}

fn choose_a_key_sound(core: &Core, desk: &Desk) {
    let tick = desk.root.join("tick.wav");
    tick_wav(&tick);
    core.client(Role::Ctl)
        .call(
            "clicks.set",
            json!({"key": {"press": [tick]}, "click": null, "volume": 0.5}),
        )
        .unwrap()
        .unwrap();
}

#[test]
fn clicks_are_silent_during_a_game_and_come_back_by_themselves() {
    let desk = Desk::new("silent");
    let core = desk.core("hypr,gamemode,clicks", &[], &[]);
    eventually(SOON, || snap(&core.socket(), "gamemode")["on"] == false);
    choose_a_key_sound(&core, &desk);
    eventually(SOON, || sound_thread_runs(&core));

    desk.focus(a_game("Half-Life"));
    eventually(SOON, || gamemode_flag(&core, "mutes_clicks"));
    eventually(SOON, || !sound_thread_runs(&core));

    desk.focus(another_window());
    eventually(SOON, || !gamemode_flag(&core, "mutes_clicks"));
    eventually(SOON, || sound_thread_runs(&core));
}

#[test]
fn turning_the_switch_off_keeps_the_sounds_during_a_game() {
    let desk = Desk::new("switch");
    let core = desk.core("hypr,gamemode,clicks", &[], &[]);
    choose_a_key_sound(&core, &desk);
    core.client(Role::Ui)
        .call("gamemode.set", json!({"mute_clicks": false}))
        .unwrap()
        .unwrap();
    desk.focus(a_game("Half-Life"));
    eventually(SOON, || snap(&core.socket(), "gamemode")["on"] == true);
    assert!(!gamemode_flag(&core, "mutes_clicks"));
    eventually(SOON, || sound_thread_runs(&core));
}
