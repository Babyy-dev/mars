#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::env;
use std::fs;
use std::io::Read as _;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use common::{Core, eventually, snap};
use mars_core_proto::Role;
use mars_core_proto::client::Client;
use serde_json::{Value, json};

const PROFILE: &str = "sys/firmware/acpi/platform_profile";

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap().flatten() {
        let p = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_tree(&e.path(), &p);
        } else {
            fs::copy(e.path(), &p).unwrap();
        }
    }
}

fn world(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base = env::temp_dir().join(format!("mars-core-power-{}-{name}", process::id()));
    fs::remove_dir_all(&base).unwrap_or_default();
    let (root, state) = (base.join("root"), base.join("state"));
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sysroot"),
        &root,
    );
    fs::create_dir_all(&state).unwrap();
    fs::write(
        state.join("power.json"),
        r#"{"charge_limit": 80, "profile": "quiet"}"#,
    )
    .unwrap();
    (base, root, state)
}

fn start(root: &Path, state: &Path, extra: &[&str]) -> Core {
    let mut args = vec!["--modules", "power"];
    args.extend_from_slice(extra);
    Core::start_with(
        &args,
        &[
            ("MARS_SYSROOT", root.to_str().unwrap()),
            ("MARS_POWER_STATE_DIR", state.to_str().unwrap()),
        ],
    )
}

fn wait_for_first_read(core: &Core) {
    eventually(Duration::from_secs(3), || {
        snap(&core.socket(), "power.firmware")
            .as_array()
            .is_some_and(|switches| !switches.is_empty())
    });
}

fn assert_recorded_topics(core: &Core) {
    wait_for_first_read(core);
    let b = snap(&core.socket(), "power.battery");
    assert_eq!(b["battery"], 79);
    assert_eq!(b["ac"], true);
    assert_eq!(b["status"], "Charging");
    assert_eq!(b["charging"], true);
    assert_eq!(b["low"], false);
    assert_eq!(b["class"], "charging");
    assert_eq!(b["mode"], "Performance");
    assert_eq!(b["footer"], "Health 82% · 562 cycles");
    let m = snap(&core.socket(), "power.mode");
    assert_eq!(m["current"], "performance");
    assert_eq!(m["note"], "Performance while plugged in");
    assert_eq!(m["profiles"].as_array().unwrap().len(), 4);
    let l = snap(&core.socket(), "power.limit");
    assert_eq!(
        (l["limit"].as_i64(), l["hint"].as_str()),
        (Some(80), Some("Holds at 80% while plugged in"))
    );
    let fw = snap(&core.socket(), "power.firmware");
    assert_eq!(fw.as_array().unwrap().len(), 2);
}

#[test]
fn the_recorded_battery_and_mode() {
    let (base, root, state) = world("read");
    let core = start(&root, &state, &[]);
    assert_recorded_topics(&core);
    fs::write(root.join(PROFILE), "quiet\n").unwrap();
    eventually(Duration::from_secs(3), || {
        snap(&core.socket(), "power.mode")["current"] == "quiet"
    });
    let mut c = core.client(Role::Ctl);
    let tip = c.call("power.cpu_now", json!({})).unwrap().unwrap();
    assert!(tip["text"].as_str().unwrap().starts_with("Load "), "{tip}");
    fs::remove_dir_all(&base).unwrap();
}

const LIMIT_FILE: &str = "sys/class/power_supply/BAT1/charge_control_end_threshold";
const USB_CHARGING: &str =
    "sys/class/firmware-attributes/samsung-galaxybook/attributes/usb_charging/current_value";
const ADAPTER_ONLINE: &str = "sys/class/power_supply/ADP1/online";
const CPUS: &str = "sys/devices/system/cpu";
const CPUS_ENERGY_PREFERENCE: &str =
    "sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference";
const NO_ACCESS: &str = "No write access: run setup.sh to install the udev rule.";

fn energy_preference(root: &Path, cpu: &str) -> PathBuf {
    root.join(CPUS)
        .join(cpu)
        .join("cpufreq/energy_performance_preference")
}

fn with_energy_preferences(root: &Path) {
    for cpu in ["cpu0", "cpu1", "cpufreq"] {
        let path = energy_preference(root, cpu);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "balance_performance\n").unwrap();
    }
}

fn saved_state(state: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(state.join("power.json")).unwrap()).unwrap()
}

fn file(root: &Path, relative: &str) -> String {
    fs::read_to_string(root.join(relative)).unwrap()
}

fn picks_a_mode_and_remembers_it_only_on_battery(c: &mut Client, root: &Path, state: &Path) {
    assert_eq!(
        c.call("power.mode", json!({"name": "low-power"})).unwrap(),
        Ok(json!({}))
    );
    assert_eq!(file(root, PROFILE), "low-power");
    for cpu in ["cpu0", "cpu1"] {
        assert_eq!(
            fs::read_to_string(energy_preference(root, cpu)).unwrap(),
            "power"
        );
    }
    assert_eq!(
        fs::read_to_string(energy_preference(root, "cpufreq")).unwrap(),
        "balance_performance\n",
        "only cpuN folders"
    );
    assert_eq!(
        saved_state(state)["profile"],
        "quiet",
        "on AC: not remembered"
    );
    fs::write(root.join(ADAPTER_ONLINE), "0\n").unwrap();
    c.call("power.mode", json!({"name": "balanced"}))
        .unwrap()
        .unwrap();
    assert_eq!(
        saved_state(state)["profile"],
        "balanced",
        "on battery: remembered"
    );
    fs::write(root.join(ADAPTER_ONLINE), "1\n").unwrap();
}

fn sets_the_limit_and_one_full_charge(c: &mut Client, core: &Core, root: &Path, state: &Path) {
    assert_eq!(
        c.call("power.limit", json!({"value": 85})).unwrap(),
        Ok(json!({}))
    );
    assert_eq!(file(root, LIMIT_FILE), "85");
    assert_eq!(saved_state(state)["charge_limit"], 85);
    assert_eq!(snap(&core.socket(), "power.limit")["limit"], 85);
    c.call("power.full_once", json!({"on": true}))
        .unwrap()
        .unwrap();
    assert_eq!(file(root, LIMIT_FILE), "100");
    let saved = saved_state(state);
    assert_eq!(
        (saved["charge_limit"].clone(), saved["full_once"].clone()),
        (json!(85), json!(true))
    );
    assert_eq!(snap(&core.socket(), "power.limit")["once"], true);
    c.call("power.limit", json!({"value": 90}))
        .unwrap()
        .unwrap();
    assert!(
        saved_state(state).get("full_once").is_none(),
        "a new limit ends 100% once"
    );
    c.call("power.full_once", json!({"on": true}))
        .unwrap()
        .unwrap();
    c.call("power.full_once", json!({"on": false}))
        .unwrap()
        .unwrap();
    assert_eq!(file(root, LIMIT_FILE), "90");
    assert!(saved_state(state).get("full_once").is_none());
}

#[test]
fn panel_writes_reach_the_tree_and_the_state_file() {
    let (base, root, state) = world("writes");
    with_energy_preferences(&root);
    let core = start(&root, &state, &[]);
    wait_for_first_read(&core);
    let mut c = core.client(Role::Ctl);
    picks_a_mode_and_remembers_it_only_on_battery(&mut c, &root, &state);
    sets_the_limit_and_one_full_charge(&mut c, &core, &root, &state);
    assert_eq!(
        c.call("power.firmware", json!({"id": "usb_charging", "on": true}))
            .unwrap(),
        Ok(json!({}))
    );
    assert_eq!(file(&root, USB_CHARGING), "1");
    eventually(Duration::from_secs(3), || {
        snap(&core.socket(), "power.firmware")[0]["on"] == true
    });
    assert_eq!(
        refusal(&mut c, "power.mode", json!({"name": "turbo"})),
        "bad_request"
    );
    assert_eq!(
        refusal(&mut c, "power.limit", json!({"value": 83})),
        "bad_request",
        "steps of 5"
    );
    fs::set_permissions(root.join(PROFILE), fs::Permissions::from_mode(0o444)).unwrap();
    let refused = c
        .call("power.mode", json!({"name": "quiet"}))
        .unwrap()
        .unwrap_err();
    assert_eq!(
        (refused.code.as_str(), refused.msg.as_str()),
        ("failed", NO_ACCESS)
    );
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn the_daemon_half_keeps_the_battery_mode_and_the_history() {
    let (base, root, state) = world("daemon");
    with_energy_preferences(&root);
    fs::write(root.join(ADAPTER_ONLINE), "0\n").unwrap();
    let core = start(&root, &state, &[]);
    eventually(Duration::from_secs(3), || {
        file(&root, PROFILE).trim() == "quiet"
    });
    eventually(Duration::from_secs(3), || {
        file(&root, CPUS_ENERGY_PREFERENCE).trim() == "balance_power"
    });
    eventually(Duration::from_secs(3), || {
        fs::read_to_string(state.join("power-history.jsonl"))
            .is_ok_and(|history| history.contains(r#""ac":0"#))
    });
    drop(core);
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn a_mode_changed_elsewhere_pops_up_unless_the_panel_shows() {
    let (base, root, state) = world("osd");
    let core = Core::start_with(
        &["--modules", "power,osd"],
        &[
            ("MARS_SYSROOT", root.to_str().unwrap()),
            ("MARS_POWER_STATE_DIR", state.to_str().unwrap()),
        ],
    );
    wait_for_first_read(&core);
    let mut ui = core.client(Role::Ui);
    ui.sub(&["osd"]).unwrap().unwrap();
    ui.call("power.details_open", json!({"on": false}))
        .unwrap()
        .unwrap();
    fs::write(root.join(PROFILE), "balanced\n").unwrap();
    let popup = common::until(&mut ui, Duration::from_secs(3), |m| {
        matches!(m, mars_core_proto::FromCore::Ev { .. })
    });
    let mars_core_proto::FromCore::Ev { data, .. } = popup else {
        unreachable!()
    };
    assert_eq!(
        data.into_owned(),
        json!({"kind": "message", "icon": "power-profile-balanced-symbolic", "text": "Balanced"})
    );
    ui.call("ui.shown", json!({"surfaces": ["power"]}))
        .unwrap()
        .unwrap();
    fs::write(root.join(PROFILE), "quiet\n").unwrap();
    eventually(Duration::from_secs(3), || {
        snap(&core.socket(), "power.mode")["current"] == "quiet"
    });
    let until = Instant::now() + Duration::from_millis(500);
    while let Some(left) = until.checked_duration_since(Instant::now()) {
        let heard = ui.recv_timeout(left).unwrap();
        assert!(
            !matches!(heard, Some(mars_core_proto::FromCore::Ev { .. })),
            "{heard:?}"
        );
    }
    drop(core);
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn observe_mode_denies_every_write() {
    let (base, root, state) = world("observe");
    fs::set_permissions(root.join(PROFILE), fs::Permissions::from_mode(0o444)).unwrap();
    let core = start(&root, &state, &["--observe"]);
    wait_for_first_read(&core);
    let m = snap(&core.socket(), "power.mode");
    assert_eq!(
        (m["writable"].as_bool(), m["error"].as_str()),
        (Some(false), Some(NO_ACCESS))
    );
    let mut c = core.client(Role::Ctl);
    for (verb, args) in [
        ("power.mode", json!({"name": "quiet"})),
        ("power.limit", json!({"value": 85})),
        ("power.full_once", json!({"on": true})),
        ("power.firmware", json!({"id": "usb_charging", "on": true})),
        ("power.awake", json!({"on": true, "for_s": 3600})),
    ] {
        assert_eq!(refusal(&mut c, verb, args), "denied", "{verb}");
    }
    assert_eq!(
        snap(&core.socket(), "power.awake"),
        json!({"on": false, "until": null})
    );
    assert_eq!(file(&root, PROFILE), "performance\n", "nothing written");
    assert_eq!(file(&root, LIMIT_FILE), "80\n");
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn the_panel_shown_reads_details_and_the_cpu_line() {
    let (base, root, state) = world("panel");
    fs::write(
        state.join("power.json"),
        r#"{"charge_limit": 80, "details_open": true, "last_sleep": {"t": 1700000000, "hours": 7.6, "lost": 4.5, "deep": 0.62}}"#,
    )
    .unwrap();
    let core = start(&root, &state, &[]);
    let mut ui = core.client(Role::Ui);
    ui.call("ui.shown", json!({"surfaces": ["power"]}))
        .unwrap()
        .unwrap();
    eventually(Duration::from_secs(3), || {
        snap(&core.socket(), "power.details")["open"] == true
    });
    let d = snap(&core.socket(), "power.details");
    assert_eq!(d["charger"], "USB-C PD · 3 A");
    assert_eq!(d["capacity"], "3.30 of 4.02 Ah");
    assert!(
        d["last_sleep"]
            .as_str()
            .unwrap()
            .starts_with("−4.5% over 7 h 36 min · 0.6%/h · 62% deep, "),
        "{d}"
    );
    eventually(Duration::from_secs(3), || {
        snap(&core.socket(), "power.cpu")["text"]
            .as_str()
            .is_some_and(|t| t.starts_with("CPU  ") && t.ends_with(" °C"))
    });
    fs::remove_dir_all(&base).unwrap();
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Allow {
    Power,
    Nothing,
}

const REFUSAL_WAIT: Duration = Duration::from_secs(3);
const POLL_EVERY: Duration = Duration::from_millis(20);

fn refusal_of_dev_core(
    dir: &Path,
    sysroot: &Path,
    state: &Path,
    allow: Allow,
) -> Option<(Option<i32>, String)> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_mars-core"));
    command
        .args(["--profile", "dev", "--dir"])
        .arg(dir)
        .args(["--modules", "power"]);
    if allow == Allow::Power {
        command.args(["--allow", "power"]);
    }
    let mut child = command
        .env("MARS_POWER_STATE_DIR", state)
        .env("MARS_SYSROOT", sysroot)
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let end = Instant::now() + REFUSAL_WAIT;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            let mut err = String::new();
            child
                .stderr
                .as_mut()
                .unwrap()
                .read_to_string(&mut err)
                .unwrap();
            return Some((status.code(), err));
        }
        if Instant::now() > end || dir.join("core.sock").exists() {
            child.kill().unwrap();
            child.wait().unwrap();
            fs::remove_file(dir.join("core.sock")).unwrap_or_default();
            return None;
        }
        thread::sleep(POLL_EVERY);
    }
}

#[test]
fn a_dev_core_that_may_write_refuses_a_state_dir_outside_its_own() {
    let base = env::temp_dir().join(format!("mars-core-power-{}-guard", process::id()));
    let (dir, elsewhere) = (base.join("dev"), base.join("elsewhere"));
    fs::create_dir_all(dir.join("state")).unwrap();
    fs::create_dir_all(&elsewhere).unwrap();
    let (code, err) = refusal_of_dev_core(&dir, &elsewhere, &elsewhere, Allow::Power).unwrap();
    assert_eq!(code, Some(2));
    assert!(err.contains("MARS_POWER_STATE_DIR must be inside"), "{err}");
    assert!(
        refusal_of_dev_core(&dir, &elsewhere, &elsewhere, Allow::Nothing).is_none(),
        "observing, it may read any dir"
    );
    assert!(
        refusal_of_dev_core(&dir, &elsewhere, &dir.join("state"), Allow::Power).is_none(),
        "its own scratch dir is fine"
    );
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn opening_the_details_publishes_them_before_the_reply() {
    for observe in [true, false] {
        let (base, root, state) = world(if observe { "open-observe" } else { "open-act" });
        fs::write(state.join("power.json"), r#"{"charge_limit": 80}"#).unwrap();
        let core = start(
            &root,
            &state,
            if observe { &["--observe"][..] } else { &[][..] },
        );
        let mut ui = core.client(Role::Ui);
        ui.sub(&["power.details"]).unwrap().unwrap();
        ui.call("ui.shown", json!({"surfaces": ["power"]}))
            .unwrap()
            .unwrap();
        eventually(Duration::from_secs(3), || {
            snap(&core.socket(), "power.details").get("open") == Some(&json!(false))
        });
        ui.call("power.details_open", json!({"on": true}))
            .unwrap()
            .unwrap();
        let mut details_first = false;
        while let Some(msg) = ui.recv_timeout(Duration::from_millis(1)).unwrap() {
            let text = serde_json::to_string(&msg).unwrap();
            details_first |= text.contains("power.details") && text.contains("capacity");
        }
        assert!(details_first, "power.details came after the reply");
        assert_eq!(snap(&core.socket(), "power.details")["open"], true);
        let saved = fs::read_to_string(state.join("power.json")).unwrap();
        assert_eq!(saved.contains("details_open"), !observe, "{saved}");
        ui.call("power.details_open", json!({"on": false}))
            .unwrap()
            .unwrap();
        assert_eq!(snap(&core.socket(), "power.details")["open"], false);
        if !observe {
            let v: Value =
                serde_json::from_str(&fs::read_to_string(state.join("power.json")).unwrap())
                    .unwrap();
            assert_eq!(v, json!({"charge_limit": 80}), "closing removes the key");
        }
        drop(core);
        fs::remove_dir_all(&base).unwrap();
    }
}

fn refusal(client: &mut Client, verb: &str, args: Value) -> String {
    client.call(verb, args).unwrap().unwrap_err().code
}
