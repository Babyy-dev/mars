#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

use common::Core;
use common::eventually;
use common::game::Desk;
use common::game::a_game;
use common::game::another_window;
use common::snap;
use mars_core_proto::Role;
use serde_json::Value;
use serde_json::json;

const SOON: Duration = Duration::from_secs(3);
const NEXT_DAEMON_TICK: Duration = Duration::from_secs(40);
const PROFILE: &str = "sys/firmware/acpi/platform_profile";
const ADAPTER_ONLINE: &str = "sys/class/power_supply/ADP1/online";
const HISTORY: &str = "power-history.jsonl";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plug {
    Charger,
    Battery,
}

struct Laptop {
    desk: Desk,
    sysroot: PathBuf,
    state: PathBuf,
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).unwrap();
        }
    }
}

impl Laptop {
    fn new(name: &str, plug: Plug) -> Laptop {
        let desk = Desk::new(name);
        let sysroot = desk.root.join("sysroot");
        let state = desk.root.join("power-state");
        copy_tree(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sysroot"),
            &sysroot,
        );
        fs::create_dir_all(&state).unwrap();
        fs::write(
            state.join("power.json"),
            r#"{"charge_limit": 80, "profile": "quiet"}"#,
        )
        .unwrap();
        let laptop = Laptop {
            desk,
            sysroot,
            state,
        };
        laptop.plug(plug);
        laptop
    }

    fn core(&self) -> Core {
        self.desk.core(
            "hypr,gamemode,power",
            &[],
            &[
                ("MARS_SYSROOT", self.sysroot.to_str().unwrap()),
                ("MARS_POWER_STATE_DIR", self.state.to_str().unwrap()),
            ],
        )
    }

    fn plug(&self, plug: Plug) {
        let online = match plug {
            Plug::Charger => "1\n",
            Plug::Battery => "0\n",
        };
        fs::write(self.sysroot.join(ADAPTER_ONLINE), online).unwrap();
    }

    fn mode(&self) -> String {
        fs::read_to_string(self.sysroot.join(PROFILE))
            .unwrap()
            .trim()
            .to_string()
    }

    fn remembered_battery_mode(&self) -> Value {
        let saved: Value =
            serde_json::from_str(&fs::read_to_string(self.state.join("power.json")).unwrap())
                .unwrap();
        saved["profile"].clone()
    }

    fn last_sampled_on(&self) -> Option<Plug> {
        let history = fs::read_to_string(self.state.join(HISTORY)).unwrap_or_default();
        let last: Value = serde_json::from_str(history.lines().last()?).unwrap();
        match last["ac"].as_i64() {
            Some(1) => Some(Plug::Charger),
            Some(0) => Some(Plug::Battery),
            _ => None,
        }
    }

    fn the_daemon_saw(&self, plug: Plug) {
        self.plug(plug);
        eventually(NEXT_DAEMON_TICK, || self.last_sampled_on() == Some(plug));
    }

    fn play(&self, core: &Core, title: &str) {
        self.desk.focus(a_game(title));
        eventually(SOON, || {
            let game_mode = snap(&core.socket(), "gamemode");
            game_mode["game"] == title && game_mode["performance"] == true
        });
    }

    fn stop_playing(&self, core: &Core) {
        self.desk.focus(another_window());
        eventually(SOON, || snap(&core.socket(), "gamemode")["on"] == false);
    }
}

fn choose_performance_on_battery(core: &Core) {
    core.client(Role::Ui)
        .call("gamemode.set", json!({"performance_on_battery": true}))
        .unwrap()
        .unwrap();
}

fn pick_by_hand(core: &Core, mode: &str) {
    core.client(Role::Ctl)
        .call("power.mode", json!({"name": mode}))
        .unwrap()
        .unwrap();
}

fn after_power_caught_up(core: &Core) {
    core.client(Role::Ctl)
        .call("power.cpu_now", json!({}))
        .unwrap()
        .unwrap();
}

#[test]
fn on_battery_a_game_holds_performance_without_remembering_it_and_lets_go_after() {
    let laptop = Laptop::new("power-hold", Plug::Battery);
    let core = laptop.core();
    eventually(SOON, || laptop.mode() == "quiet");
    choose_performance_on_battery(&core);

    laptop.play(&core, "Half-Life");
    eventually(SOON, || laptop.mode() == "performance");
    after_power_caught_up(&core);
    assert_eq!(laptop.remembered_battery_mode(), "quiet");

    laptop.stop_playing(&core);
    eventually(SOON, || laptop.mode() == "quiet");
    after_power_caught_up(&core);
    assert_eq!(laptop.remembered_battery_mode(), "quiet");
}

#[test]
fn a_mode_picked_during_the_game_outlasts_a_new_title_a_replug_and_the_game() {
    let laptop = Laptop::new("power-picked", Plug::Battery);
    let core = laptop.core();
    eventually(SOON, || laptop.mode() == "quiet");
    choose_performance_on_battery(&core);
    laptop.play(&core, "Half-Life");
    eventually(SOON, || laptop.mode() == "performance");

    pick_by_hand(&core, "balanced");
    assert_eq!(laptop.mode(), "balanced");
    assert_eq!(laptop.remembered_battery_mode(), "balanced");

    laptop.play(&core, "Half-Life: paused");
    after_power_caught_up(&core);
    assert_eq!(laptop.mode(), "balanced", "the same game goes on");

    laptop.the_daemon_saw(Plug::Charger);
    assert_eq!(laptop.mode(), "performance");
    laptop.the_daemon_saw(Plug::Battery);
    assert_eq!(laptop.mode(), "balanced", "the pick, not the game's hold");

    laptop.stop_playing(&core);
    after_power_caught_up(&core);
    assert_eq!(laptop.mode(), "balanced");
    assert_eq!(laptop.remembered_battery_mode(), "balanced");
}

#[test]
fn unplugging_during_a_game_ends_on_performance() {
    let laptop = Laptop::new("power-unplug", Plug::Charger);
    let core = laptop.core();
    choose_performance_on_battery(&core);
    laptop.play(&core, "Half-Life");
    after_power_caught_up(&core);
    assert_eq!(laptop.mode(), "performance");

    laptop.the_daemon_saw(Plug::Battery);
    assert_eq!(laptop.mode(), "performance");
    assert_eq!(laptop.remembered_battery_mode(), "quiet");

    laptop.stop_playing(&core);
    eventually(SOON, || laptop.mode() == "quiet");
}

#[test]
fn on_the_charger_the_game_leaves_the_mode_alone() {
    let laptop = Laptop::new("power-charger", Plug::Charger);
    let core = laptop.core();
    choose_performance_on_battery(&core);
    pick_by_hand(&core, "low-power");

    laptop.play(&core, "Half-Life");
    after_power_caught_up(&core);
    assert_eq!(laptop.mode(), "low-power");

    laptop.stop_playing(&core);
    after_power_caught_up(&core);
    assert_eq!(laptop.mode(), "low-power");
    assert_eq!(laptop.remembered_battery_mode(), "quiet");
}

#[test]
fn a_core_restarted_during_the_game_keeps_holding_and_still_lets_go() {
    let laptop = Laptop::new("power-restart", Plug::Battery);
    let mut core = laptop.core();
    eventually(SOON, || laptop.mode() == "quiet");
    choose_performance_on_battery(&core);
    laptop.play(&core, "Half-Life");
    eventually(SOON, || laptop.mode() == "performance");

    core.restart();
    eventually(SOON, || {
        snap(&core.socket(), "gamemode")["performance"] == true
    });
    eventually(SOON, || laptop.mode() == "performance");
    after_power_caught_up(&core);
    assert_eq!(laptop.remembered_battery_mode(), "quiet");

    laptop.stop_playing(&core);
    eventually(SOON, || laptop.mode() == "quiet");
}
