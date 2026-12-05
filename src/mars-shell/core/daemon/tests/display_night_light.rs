#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use common::{Core, SHORT_WAIT, eventually, snap};
use mars_core_proto::Role;
use mars_core_proto::client::Client;
use serde_json::{Value, json};

const NO_WORD_WITHIN: Duration = Duration::from_millis(300);

fn scratch(name: &str) -> PathBuf {
    let d = env::temp_dir().join(format!("mars-core-night-{}-{name}", process::id()));
    fs::remove_dir_all(&d).unwrap_or_default();
    fs::create_dir_all(&d).unwrap();
    d
}

fn fake_night_light(run: &Path) -> mpsc::Receiver<String> {
    let listener = UnixListener::bind(run.join("mars-nightlight.sock")).unwrap();
    let (heard, lines) = mpsc::channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut line = String::new();
            BufReader::new(&stream)
                .read_line(&mut line)
                .unwrap_or_default();
            stream.write_all(b"off\n").unwrap_or_default();
            if heard.send(line.trim_end().to_string()).is_err() {
                return;
            }
        }
    });
    lines
}

fn refused(ui: &mut Client, verb: &str, args: Value) -> String {
    ui.call(verb, args).unwrap().unwrap_err().code
}

struct Dirs {
    root: PathBuf,
    run: PathBuf,
    config: PathBuf,
}

impl Dirs {
    fn start(&self, observe: bool) -> Core {
        let mut args = vec!["--modules", "display"];
        if observe {
            args.push("--observe");
        }
        Core::start_with(
            &args,
            &[
                ("MARS_SYSROOT", self.root.to_str().unwrap()),
                ("XDG_RUNTIME_DIR", self.run.to_str().unwrap()),
                ("XDG_CONFIG_HOME", self.config.to_str().unwrap()),
            ],
        )
    }
}

fn settings_reach_the_daemon(
    ui: &mut Client,
    heard: &mpsc::Receiver<String>,
    core: &Core,
    config: &Path,
) {
    let conf = core.dir.join("state/mars/nightlight.conf");
    ui.call(
        "display.nightlight_set",
        json!({"from": "22:30", "warmth": 2900}),
    )
    .unwrap()
    .unwrap();
    assert_eq!(heard.recv_timeout(SHORT_WAIT).unwrap(), "reload");
    let written = fs::read_to_string(&conf).unwrap();
    assert!(
        written.contains("schedule=custom\nfrom=22:30\nto=07:00\nwarmth=2900\n"),
        "{written}"
    );
    let saved = fs::read_to_string(config.join("mars/settings.toml")).unwrap();
    assert!(
        saved.contains("[nightlight]")
            && saved.contains("from = \"22:30\"")
            && saved.contains("warmth = 2900")
            && !saved.contains("schedule"),
        "{saved}"
    );
    ui.call("display.nightlight_set", json!({"from": "22:30"}))
        .unwrap()
        .unwrap();
    assert!(
        heard.recv_timeout(NO_WORD_WITHIN).is_err(),
        "an unchanged file is no reload"
    );
}

fn wrong_values_are_refused(ui: &mut Client) {
    for wrong in [
        json!({}),
        json!({"from": "7:00"}),
        json!({"to": "25:00"}),
        json!({"warmth": 100}),
        json!({"warmth": 6000}),
        json!({"to": "22:30"}),
        json!({"from": "09:15", "to": "09:15"}),
        json!({"schedule": "always"}),
        json!({"latitude": 10}),
    ] {
        assert_eq!(
            refused(ui, "display.nightlight_set", wrong.clone()),
            "bad_request",
            "{wrong}"
        );
    }
    assert_eq!(
        refused(ui, "display.nightlight_preview", json!({"warmth": "warm"})),
        "bad_request"
    );
}

fn the_topic_shows_the_choice_and_its_range(core: &Core) {
    let display = snap(&core.socket(), "display");
    let shown = &display["nightlight"];
    let keys = [
        "schedule",
        "from",
        "to",
        "warmth",
        "warmth_min",
        "warmth_max",
    ];
    let wanted = json!(["custom", "22:30", "07:00", 2900, 2700, 5000]);
    assert_eq!(json!(keys.map(|key| &shown[key])), wanted);
}

fn sunset_needs_a_place(ui: &mut Client, heard: &mpsc::Receiver<String>, core: &Core, run: &Path) {
    fs::write(
        run.join("mars-nightlight.state"),
        "on=0 until=0 until_is=none until_sun=0 held=0 sunset=0 sunrise=0 place=0\n",
    )
    .unwrap();
    eventually(SHORT_WAIT, || {
        snap(&core.socket(), "display")["nightlight"]["running"] == true
    });
    assert_eq!(
        refused(ui, "display.nightlight_set", json!({"schedule": "sunset"})),
        "bad_request",
        "no place, no sunset"
    );
    ui.call("display.nightlight_set", json!({"schedule": "off"}))
        .unwrap()
        .unwrap();
    assert_eq!(heard.recv_timeout(SHORT_WAIT).unwrap(), "reload");
}

#[test]
fn night_light_settings_saved_rendered_and_told() {
    let dirs = Dirs {
        root: scratch("sys"),
        run: scratch("run"),
        config: scratch("config"),
    };
    let heard = fake_night_light(&dirs.run);
    let core = dirs.start(false);
    assert_eq!(
        heard.recv_timeout(SHORT_WAIT).unwrap(),
        "reload",
        "a first start writes the defaults"
    );
    let mut ui = core.client(Role::Ui);
    settings_reach_the_daemon(&mut ui, &heard, &core, &dirs.config);
    the_topic_shows_the_choice_and_its_range(&core);
    wrong_values_are_refused(&mut ui);
    ui.call("display.nightlight_preview", json!({"warmth": 3000}))
        .unwrap()
        .unwrap();
    assert_eq!(heard.recv_timeout(SHORT_WAIT).unwrap(), "preview 3000");
    ui.call("display.nightlight", json!({"on": true}))
        .unwrap()
        .unwrap();
    assert_eq!(heard.recv_timeout(SHORT_WAIT).unwrap(), "on");
    sunset_needs_a_place(&mut ui, &heard, &core, &dirs.run);
    drop((ui, core));
    let observing = dirs.start(true);
    let mut ui = observing.client(Role::Ui);
    for verb in ["display.nightlight_set", "display.nightlight_preview"] {
        assert_eq!(
            refused(&mut ui, verb, json!({"warmth": 3000})),
            "denied",
            "{verb}"
        );
    }
    drop((ui, observing));
    for dir in [dirs.root, dirs.run, dirs.config] {
        fs::remove_dir_all(dir).unwrap();
    }
}
