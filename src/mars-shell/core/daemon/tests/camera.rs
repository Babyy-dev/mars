#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::env;
use std::fs;
use std::fs::File;
use std::io::Write;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process;
use std::thread;
use std::time::{Duration, SystemTime};

use common::{Core, eventually, remove_dir_if_present, snap};
use mars_core_proto::Role;
use mars_core_proto::client::Client;
use serde_json::{Value, json};

const SOON: Duration = Duration::from_secs(3);
const A_SAMPLE_LATER: Duration = Duration::from_secs(6);
const STREAM_PID: u32 = 4100;
const FAKE_GST_LAUNCH: &str = r#"#!/bin/sh
trap 'interrupted=1' INT
run=0
while [ -e "ROOM/gst/$run.args" ]; do run=$((run + 1)); done
for argument in "$@"; do printf '%s\n' "$argument"; done > "ROOM/gst/$run.args"
echo $$ > "ROOM/gst/$run.pid"
for argument in "$@"; do
    case "$argument" in
        location=*) out="${argument#location=}" ;;
        -e) clip=1 ;;
    esac
done
if [ -e ROOM/gst/fail ]; then
    : > "$out"
    echo "ERROR: from element /GstPipeline:pipeline0/GstV4l2Src:v4l2src0: Device '/dev/video9' is busy." >&2
    echo "Additional debug info:" >&2
    echo "Failed to set pipeline to PAUSED." >&2
    exit 1
fi
printf 'picture' > "$out"
[ -z "$clip" ] && exit 0
while [ -z "$interrupted" ] && [ ! -e ROOM/gst/die ]; do /usr/bin/sleep 0.05; done
if [ -n "$interrupted" ]; then
    printf ' finished' >> "$out"
    exit 0
fi
echo "ERROR: from element /GstPipeline:pipeline0/GstPulseSrc:pulsesrc0: Could not open audio device for recording." >&2
exit 1
"#;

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
            "bin",
            "gst",
        ] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        let fake = root.join("bin/gst-launch-1.0");
        fs::write(
            &fake,
            FAKE_GST_LAUNCH.replace("ROOM", root.to_str().unwrap()),
        )
        .unwrap();
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
        Room { root }
    }

    fn core(&self, extra: &[&str]) -> Core {
        let mut args = vec!["--modules", "camera"];
        args.extend_from_slice(extra);
        let run = self.root.join("run");
        let config = self.root.join("config");
        let bin = self.root.join("bin");
        Core::start_with(
            &args,
            &[
                ("PATH", bin.to_str().unwrap()),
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
        let socket = self.root.join("run/mars/energy.sock");
        fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(socket).unwrap();
        let reply = format!("intel-rapl:0 package-0 {microjoules} 262143328850\n");
        thread::spawn(move || {
            for stream in listener.incoming() {
                stream.unwrap().write_all(reply.as_bytes()).unwrap();
            }
        });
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
    eventually(SOON, || state(core).get("on").is_some());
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

    room.monitor_says("on = 1\nstream = 4100\nengine = intel\npreview = 1\n");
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

    room.monitor_says("on = 0\nstream = 0\nsource = none\npreview = 0\nswitched_off = 1\n");
    eventually(SOON, || state(&core)["on"] == false);
    let off = state(&core);
    assert_eq!(off["source"], Value::Null);
    assert_eq!(off["usage"], Value::Null);
    assert_eq!(off["switched_off"], true);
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

impl Room {
    fn runs(&self) -> Vec<Vec<String>> {
        (0..)
            .map_while(|run| fs::read_to_string(self.root.join(format!("gst/{run}.args"))).ok())
            .map(|args| args.lines().map(ToString::to_string).collect())
            .collect()
    }

    fn started(&self, run: usize) -> u32 {
        let pid_file = self.root.join(format!("gst/{run}.pid"));
        eventually(SOON, || {
            fs::read_to_string(&pid_file).is_ok_and(|pid| pid.ends_with('\n'))
        });
        fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap()
    }

    fn gst_will(&self, what: &str) {
        fs::write(self.root.join("gst").join(what), "").unwrap();
    }
}

fn captures(core: &Core) -> PathBuf {
    core.dir.join("cache/mars/camera")
}

fn path_in(answer: &Value) -> PathBuf {
    PathBuf::from(answer["path"].as_str().unwrap())
}

fn file_names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn is_named_like(path: &Path, stem: &str, extension: &str) -> bool {
    let name = path.file_name().unwrap().to_string_lossy();
    let Some(time) = name
        .strip_prefix(&format!("{stem} "))
        .and_then(|rest| rest.strip_suffix(&format!(".{extension}")))
    else {
        return false;
    };
    let shape = time.replace(|c: char| c.is_ascii_digit(), "0");
    shape == "0000-00-00 00.00.00"
}

fn recording(core: &Core) -> bool {
    state(core)["recording"] == true
}

const WATCHING: &str = "on = 1\nstream = 4100\nengine = intel\npreview = 1\n";

const STILL_PIPELINE: &str = "-q v4l2src device=/dev/video9 num-buffers=1 ! videoconvert ! \
    jpegenc quality=92 ! filesink";
const CLIP_PIPELINE: &str = "-q -e v4l2src device=/dev/video9 ! videoconvert ! vapostproc ! \
    video/x-raw(memory:VAMemory),width=1280,height=720 ! vah264enc bitrate=2500 key-int-max=60 ! \
    h264parse ! mux. pulsesrc ! audioconvert ! audioresample ! fdkaacenc bitrate=96000 ! mux. \
    mp4mux name=mux faststart=true ! filesink";

fn arguments(pipeline: &str, file: &Path) -> Vec<String> {
    let mut arguments: Vec<String> = pipeline.split_whitespace().map(String::from).collect();
    arguments.push(format!("location={}", file.display()));
    arguments
}

#[test]
fn nothing_is_captured_without_a_picture_or_with_the_wrong_words() {
    let room = Room::new("refused");
    let core = room.core(&[]);
    assert_eq!(first_state(&core)["recording"], false);
    let mut ui = core.client(Role::Ui);
    for verb in ["camera.snap", "camera.record"] {
        let off = ui.call(verb, json!({"on": true})).unwrap().unwrap_err();
        assert_eq!(
            (off.code.as_str(), off.msg.as_str()),
            ("unavailable", "the camera isn't on")
        );
    }
    room.monitor_says("on = 0\nstream = 0\nsource = none\npreview = 1\nswitched_off = 1\n");
    eventually(SOON, || state(&core)["switched_off"] == true);
    for verb in ["camera.snap", "camera.record"] {
        let switched_off = ui.call(verb, json!({"on": true})).unwrap().unwrap_err();
        assert_eq!(switched_off.code, "unavailable");
        assert_eq!(switched_off.msg, "the camera is switched off (Fn+F11)");
    }
    room.monitor_says("on = 1\nstream = 4100\nengine = intel\npreview = 0\n");
    eventually(SOON, || state(&core)["on"] == true);
    let unwatched = ui
        .call("camera.record", json!({"on": true}))
        .unwrap()
        .unwrap_err();
    assert_eq!(unwatched.code, "unavailable");
    assert_eq!(unwatched.msg, "the viewfinder isn't open");
    let none = ui
        .call("camera.record", json!({"on": false, "keep": true}))
        .unwrap()
        .unwrap_err();
    assert_eq!(
        (none.code.as_str(), none.msg.as_str()),
        ("not_found", "no clip is recording")
    );
    for wrong in [json!({}), json!({"on": 1}), json!({"on": false})] {
        assert_eq!(
            refusal(&mut ui, "camera.record", wrong.clone()),
            "bad_request",
            "{wrong}"
        );
    }
    assert!(room.runs().is_empty());
}

#[test]
fn a_photo_is_taken_from_the_loopback_after_day_old_captures_are_pruned() {
    let room = Room::new("snap");
    let core = room.core(&[]);
    first_state(&core);
    room.monitor_says("on = 1\nstream = 4100\nengine = intel\npreview = 0\n");
    eventually(SOON, || state(&core)["on"] == true);
    let folder = captures(&core);
    fs::create_dir_all(&folder).unwrap();
    let stale = folder.join("Photo sent yesterday.jpg");
    let fresh = folder.join("Photo sent just now.jpg");
    fs::write(&stale, "old").unwrap();
    fs::write(&fresh, "new").unwrap();
    let two_days_ago = SystemTime::now() - Duration::from_hours(48);
    let stale_file = File::options().write(true).open(&stale).unwrap();
    stale_file.set_modified(two_days_ago).unwrap();
    let mut ui = core.client(Role::Ui);

    let photo = path_in(&ui.call("camera.snap", json!({})).unwrap().unwrap());
    assert_eq!(photo.parent(), Some(folder.as_path()));
    assert!(is_named_like(&photo, "Photo", "jpg"), "{}", photo.display());
    assert_eq!(fs::read_to_string(&photo).unwrap(), "picture");
    assert!(!stale.exists(), "a day-old capture is pruned");
    assert!(fresh.exists());
    assert_eq!(room.runs(), [arguments(STILL_PIPELINE, &photo)]);

    room.gst_will("fail");
    let failed = ui.call("camera.snap", json!({})).unwrap().unwrap_err();
    assert_eq!(failed.code, "failed");
    assert_eq!(failed.msg, "Device '/dev/video9' is busy.");
    let photo_name = photo.file_name().unwrap().to_string_lossy();
    assert_eq!(
        file_names(&folder),
        [photo_name.as_ref(), "Photo sent just now.jpg"],
        "the failed photo leaves no file"
    );
}

#[test]
fn a_kept_clip_is_finished_by_eos_and_a_dropped_one_is_deleted() {
    let room = Room::new("record");
    let core = room.core(&[]);
    first_state(&core);
    room.monitor_says(WATCHING);
    eventually(SOON, || state(&core)["preview"] == true);
    let mut ui = core.client(Role::Ui);

    ui.call("camera.record", json!({"on": true}))
        .unwrap()
        .unwrap();
    assert!(recording(&core), "the state says so before the reply");
    room.started(0);
    let busy = ui
        .call("camera.record", json!({"on": true}))
        .unwrap()
        .unwrap_err();
    assert_eq!(
        (busy.code.as_str(), busy.msg.as_str()),
        ("busy", "a clip is already recording")
    );
    let kept = ui.call("camera.record", json!({"on": false, "keep": true}));
    let video = path_in(&kept.unwrap().unwrap());
    assert!(!recording(&core));
    assert_eq!(video.parent(), Some(captures(&core).as_path()));
    assert!(is_named_like(&video, "Video", "mp4"), "{}", video.display());
    assert_eq!(
        fs::read_to_string(&video).unwrap(),
        "picture finished",
        "ended by EOS, not killed"
    );
    let video_name = video.file_name().unwrap().to_string_lossy();
    let unfinished = captures(&core).join(format!(".{video_name}"));
    assert_eq!(room.runs()[0], arguments(CLIP_PIPELINE, &unfinished));

    ui.call("camera.record", json!({"on": true}))
        .unwrap()
        .unwrap();
    room.started(1);
    let dropped = ui.call("camera.record", json!({"on": false, "keep": false}));
    assert_eq!(dropped.unwrap().unwrap(), json!({}));
    assert!(!recording(&core));
    assert_eq!(file_names(&captures(&core)), [video_name]);
}

#[test]
fn a_clip_nobody_can_end_is_dropped() {
    let room = Room::new("dropped");
    room.add_process(4200, "ffmpeg", true);
    let core = room.core(&[]);
    first_state(&core);
    room.monitor_says(WATCHING);
    eventually(SOON, || state(&core)["preview"] == true);
    let mut ui = core.client(Role::Ui);

    ui.call("camera.record", json!({"on": true}))
        .unwrap()
        .unwrap();
    let capturing = room.started(0);
    let folder = room.root.join("proc").join(capturing.to_string());
    fs::create_dir_all(folder.join("fd")).unwrap();
    fs::write(folder.join("comm"), "gst-launch-1.0\n").unwrap();
    let stat = format!(
        "{capturing} (gst-launch-1.0) S {} {capturing} {capturing} 0",
        core.pid()
    );
    fs::write(folder.join("stat"), stat).unwrap();
    symlink("/dev/video9", folder.join("fd/5")).unwrap();
    room.monitor_says("on = 1\nstream = 4100\nengine = libcamera\npreview = 1\n");
    eventually(SOON, || state(&core)["source"] == "libcamera");
    assert_eq!(
        state(&core)["apps"],
        json!(["ffmpeg"]),
        "core's own capture is no other app"
    );

    room.monitor_says("on = 1\nstream = 4100\nengine = intel\npreview = 0\n");
    eventually(SOON, || !recording(&core));
    assert!(
        file_names(&captures(&core)).is_empty(),
        "the clip is deleted"
    );
    let mut apps: Vec<String> = serde_json::from_value(state(&core)["apps"].clone()).unwrap();
    apps.sort();
    assert_eq!(apps, ["ffmpeg", "gst-launch-1.0"], "no longer ours");

    room.monitor_says(WATCHING);
    eventually(SOON, || state(&core)["preview"] == true);
    ui.call("camera.record", json!({"on": true}))
        .unwrap()
        .unwrap();
    room.gst_will("die");
    eventually(SOON, || !recording(&core));
    assert!(file_names(&captures(&core)).is_empty());
    assert_eq!(
        refusal(&mut ui, "camera.record", json!({"on": false, "keep": true})),
        "not_found"
    );
}

#[test]
fn a_clip_left_unfinished_is_removed_when_the_module_starts() {
    let room = Room::new("restart");
    let mut core = room.core(&[]);
    first_state(&core);
    let left = captures(&core).join(".Video 2026-11-21 01.30.12.mp4");
    let kept = captures(&core).join("Video 2026-11-21 01.29.00.mp4");
    fs::create_dir_all(captures(&core)).unwrap();
    fs::write(&left, "half").unwrap();
    fs::write(&kept, "whole").unwrap();
    core.restart();
    first_state(&core);
    eventually(SOON, || !left.exists());
    assert!(kept.exists());
}

#[test]
fn an_observing_core_takes_no_photo_and_records_nothing() {
    let room = Room::new("observing-capture");
    let core = room.core(&["--observe"]);
    first_state(&core);
    room.monitor_says(WATCHING);
    eventually(SOON, || state(&core)["preview"] == true);
    let mut ui = core.client(Role::Ui);
    assert_eq!(refusal(&mut ui, "camera.snap", json!({})), "denied");
    assert_eq!(
        refusal(&mut ui, "camera.record", json!({"on": true})),
        "denied"
    );
    assert!(room.runs().is_empty());
    assert!(!recording(&core));
}
