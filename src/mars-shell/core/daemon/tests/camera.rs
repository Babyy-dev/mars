#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::env;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::process;
use std::time::Duration;

use common::{Core, eventually, remove_dir_if_present, snap};
use mars_core_proto::Role;
use mars_core_proto::client::Client;
use serde_json::{Value, json};

const SOON: Duration = Duration::from_secs(3);
const A_SAMPLE_LATER: Duration = Duration::from_secs(6);
const STREAM_PID: u32 = 4100;

struct Room {
    root: PathBuf,
}

impl Room {
    fn new(name: &str) -> Room {
        let root = env::temp_dir().join(format!("mars-core-camera-{}-{name}", process::id()));
        remove_dir_if_present(&root);
        for folder in [
            "run",
            "config/mars",
            "sys/devices/virtual/video4linux/video9",
        ] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        Room { root }
    }

    fn core(&self, extra: &[&str]) -> Core {
        let mut args = vec!["--modules", "camera"];
        args.extend_from_slice(extra);
        let run = self.root.join("run");
        let config = self.root.join("config");
        Core::start_with(
            &args,
            &[
                ("XDG_RUNTIME_DIR", run.to_str().unwrap()),
                ("XDG_CONFIG_HOME", config.to_str().unwrap()),
                ("MARS_SYSROOT", self.root.to_str().unwrap()),
                ("HYPRLAND_INSTANCE_SIGNATURE", "none"),
            ],
        )
    }

    fn file(&self, name: &str) -> String {
        fs::read_to_string(self.root.join("config/mars").join(name)).unwrap_or_default()
    }

    fn monitor_says(&self, state: &str) {
        let folder = self.root.join("run/mars-camera");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("state.new"), state).unwrap();
        fs::rename(folder.join("state.new"), folder.join("state")).unwrap();
    }

    fn add_process(&self, pid: u32, program: &str, holds_the_camera: bool) {
        let folder = self.root.join("proc").join(pid.to_string());
        fs::create_dir_all(folder.join("fd")).unwrap();
        fs::write(folder.join("comm"), format!("{program}\n")).unwrap();
        let stat = format!("{pid} ({program}) S 1 {pid} {pid} 0 -1 0 0 0 0 0 250 70 0 0");
        fs::write(folder.join("stat"), stat).unwrap();
        fs::write(folder.join("status"), "Name:\tx\nVmRSS:\t  227328 kB\n").unwrap();
        if holds_the_camera {
            symlink("/dev/video9", folder.join("fd/5")).unwrap();
        }
    }

    fn package_energy(&self, microjoules: u64) {
        let rapl = self.root.join("sys/class/powercap/intel-rapl:0");
        fs::create_dir_all(&rapl).unwrap();
        fs::write(rapl.join("energy_uj"), microjoules.to_string()).unwrap();
        fs::write(rapl.join("max_energy_range_uj"), "262143328850").unwrap();
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        remove_dir_if_present(&self.root);
    }
}

fn state(core: &Core) -> Value {
    snap(&core.socket(), "camera")
}

fn first_state(core: &Core) -> Value {
    eventually(SOON, || state(core) != Value::Null);
    state(core)
}

fn preset_names(state: &Value) -> Vec<String> {
    state["presets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|preset| preset["name"].as_str().unwrap().to_string())
        .collect()
}

fn conf_value(conf: &str, key: &str) -> Option<String> {
    conf.lines().find_map(|line| {
        let (name, value) = line.split_once(" = ")?;
        (name == key).then(|| value.to_string())
    })
}

#[test]
fn choices_are_read_at_start_and_written_to_camera_conf_once() {
    let room = Room::new("start");
    fs::write(
        room.root.join("config/mars/settings.toml"),
        "[camera]\npreset = \"Warm\"\nfps = 24\n\n[camera.values]\nwarmth = 35\nsaturation = 110\nskin = 20\nexposure = 9\n",
    )
    .unwrap();
    let core = room.core(&[]);
    let started = first_state(&core);
    assert_eq!(started["values"]["exposure"], 3, "clamped to the range");
    assert_eq!(started["values"]["contrast"], 100);
    assert_eq!(started["fps"], 24);
    assert_eq!(started["preset"], "Warm");
    assert_eq!(started["edited"], true);
    assert_eq!(started["on"], false);
    assert_eq!(started["usage"], Value::Null);
    assert_eq!(started["fps_choices"], json!([30, 24, 15]));
    assert_eq!(
        started["ranges"]["saturation"],
        json!({"min": 0, "max": 200, "neutral": 100, "step": 1})
    );
    let conf = room.file("camera.conf");
    assert_eq!(conf_value(&conf, "warmth").as_deref(), Some("35"));
    assert_eq!(conf_value(&conf, "exposure").as_deref(), Some("3"));
    assert_eq!(conf_value(&conf, "fps").as_deref(), Some("24"));
    assert_eq!(conf_value(&conf, "mirror").as_deref(), Some("0"));
    assert_eq!(conf.lines().count(), 11, "{conf}");
}

#[test]
fn values_are_set_clamped_and_saved_and_bad_ones_are_refused() {
    let room = Room::new("set");
    let core = room.core(&[]);
    let natural = first_state(&core);
    assert_eq!(natural["preset"], "Natural");
    assert_eq!(natural["edited"], false);

    let mut ui = core.client(Role::Ui);
    ui.call(
        "camera.set",
        json!({"values": {"warmth": 10.4, "denoise": 400}, "fps": 15}),
    )
    .unwrap()
    .unwrap();
    let set = state(&core);
    assert_eq!(set["values"]["warmth"], 10);
    assert_eq!(set["values"]["denoise"], 100);
    assert_eq!(set["fps"], 15);
    assert_eq!(set["preset"], "Natural");
    assert_eq!(set["edited"], true);
    let saved = room.file("settings.toml");
    assert!(saved.contains("[camera.values]"), "{saved}");
    assert!(saved.contains("warmth = 10\n"), "{saved}");
    assert!(saved.contains("fps = 15\n"), "{saved}");
    assert_eq!(
        conf_value(&room.file("camera.conf"), "denoise").as_deref(),
        Some("100")
    );

    ui.call("camera.set", json!({"mirror": true}))
        .unwrap()
        .unwrap();
    let mirrored = state(&core);
    assert_eq!(mirrored["mirror"], true);
    assert_eq!(
        mirrored["values"]["warmth"], 10,
        "mirroring keeps the values"
    );
    assert!(room.file("settings.toml").contains("mirror = true\n"));
    assert_eq!(
        conf_value(&room.file("camera.conf"), "mirror").as_deref(),
        Some("1")
    );
    ui.call("camera.preset", json!({"name": "Natural"}))
        .unwrap()
        .unwrap();
    assert_eq!(state(&core)["mirror"], true, "a preset doesn't unmirror");

    for wrong in [
        json!({}),
        json!({"mirror": 1}),
        json!({"fps": 20}),
        json!({"values": {"glow": 1}}),
        json!({"values": {"warmth": "warm"}}),
        json!({"values": 3}),
    ] {
        let refused = ui.call("camera.set", wrong.clone()).unwrap().unwrap_err();
        assert_eq!(refused.code, "bad_request", "{wrong}");
    }
}

fn refusal(ui: &mut Client, verb: &str, args: Value) -> String {
    ui.call(verb, args).unwrap().unwrap_err().code
}

#[test]
fn own_presets_are_saved_arranged_and_forgotten() {
    let room = Room::new("presets");
    let core = room.core(&[]);
    let mut ui = core.client(Role::Ui);
    ui.call("camera.set", json!({"values": {"brightness": 20}}))
        .unwrap()
        .unwrap();
    ui.call("camera.save", json!({"name": " Desk "}))
        .unwrap()
        .unwrap();
    let saved = state(&core);
    assert_eq!(saved["preset"], "Desk");
    assert_eq!(saved["edited"], false);
    let desk = saved["presets"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(desk["name"], "Desk");
    assert_eq!(desk["own"], true);
    assert_eq!(desk["values"]["brightness"], 20);
    assert_eq!(desk["fps"], 30);
    assert_eq!(
        refusal(&mut ui, "camera.save", json!({"name": "natural"})),
        "exists"
    );
    assert_eq!(
        refusal(&mut ui, "camera.save", json!({"name": "  "})),
        "bad_request"
    );

    let arrange = json!({"preset": "Desk", "before": "Natural"});
    ui.call("camera.arrange", arrange).unwrap().unwrap();
    ui.call("camera.arrange", json!({"preset": "Soft"}))
        .unwrap()
        .unwrap();
    let arranged = preset_names(&state(&core));
    assert_eq!(arranged.first().map(String::as_str), Some("Desk"));
    assert_eq!(arranged.last().map(String::as_str), Some("Soft"));
    assert_eq!(
        refusal(&mut ui, "camera.arrange", json!({"preset": "Gone"})),
        "not_found"
    );

    assert_eq!(
        refusal(&mut ui, "camera.forget", json!({"name": "Soft"})),
        "bad_request"
    );
    assert_eq!(
        refusal(&mut ui, "camera.forget", json!({"name": "Gone"})),
        "not_found"
    );
    ui.call("camera.forget", json!({"name": "Desk"}))
        .unwrap()
        .unwrap();
    let forgotten = state(&core);
    assert!(!preset_names(&forgotten).contains(&"Desk".to_string()));
    assert_eq!(
        forgotten["preset"],
        Value::Null,
        "brightness 20 is no preset's"
    );
    assert_eq!(forgotten["edited"], true);
    let settings = room.file("settings.toml");
    assert!(!settings.contains("[camera.presets.Desk]"), "{settings}");
    assert!(!settings.contains("\"Desk\","), "{settings}");
}

#[test]
fn a_built_in_preset_brings_its_values_and_frame_rate() {
    let room = Room::new("built-in");
    let core = room.core(&[]);
    let mut ui = core.client(Role::Ui);
    ui.call("camera.set", json!({"values": {"brightness": 20}}))
        .unwrap()
        .unwrap();
    ui.call("camera.preset", json!({"name": "Less grain"}))
        .unwrap()
        .unwrap();
    let dim = state(&core);
    assert_eq!(dim["preset"], "Less grain");
    assert_eq!(dim["edited"], false);
    assert_eq!(dim["fps"], 15);
    assert_eq!(dim["values"]["shadows"], 100);
    assert_eq!(dim["values"]["brightness"], 0);
    assert_eq!(
        conf_value(&room.file("camera.conf"), "fps").as_deref(),
        Some("15")
    );
    assert_eq!(
        refusal(&mut ui, "camera.preset", json!({"name": "Gone"})),
        "not_found"
    );
}

#[test]
fn the_streams_facts_follow_the_monitors_file_and_usage_is_sampled_only_while_on() {
    let room = Room::new("live");
    room.package_energy(1_000_000);
    room.add_process(STREAM_PID, "mars-camera-str", true);
    room.add_process(4200, "ffmpeg", true);
    room.add_process(4300, "bash", false);
    let core = room.core(&[]);
    assert_eq!(first_state(&core)["on"], false);

    room.monitor_says("on = 1\nstream = 4100\nsource = intel\npreview = 1\n");
    eventually(SOON, || state(&core)["on"] == true);
    let on = state(&core);
    assert_eq!(on["source"], "intel");
    assert_eq!(on["preview"], true);
    assert_eq!(on["apps"], json!(["ffmpeg"]));
    assert_eq!(on["usage"], Value::Null, "one sample makes no usage yet");

    eventually(A_SAMPLE_LATER, || state(&core)["usage"] != Value::Null);
    let usage = state(&core)["usage"].clone();
    assert_eq!(usage["memory_mb"], 222.0);
    assert_eq!(usage["cpu"], 0.0);
    assert_eq!(usage["watts"], 0.0);

    room.monitor_says("on = 0\nstream = 0\nsource = none\npreview = 0\n");
    eventually(SOON, || state(&core)["on"] == false);
    let off = state(&core);
    assert_eq!(off["source"], Value::Null);
    assert_eq!(off["usage"], Value::Null);
}

#[test]
fn an_observing_core_shows_the_choices_and_writes_nothing() {
    let room = Room::new("observing");
    let core = room.core(&["--observe"]);
    assert_eq!(first_state(&core)["preset"], "Natural");
    let mut ui = core.client(Role::Ui);
    let refused = ui
        .call("camera.set", json!({"fps": 15}))
        .unwrap()
        .unwrap_err();
    assert_eq!(refused.code, "denied");
    assert!(!room.root.join("config/mars/camera.conf").exists());
    assert_eq!(room.file("settings.toml"), "");
}
