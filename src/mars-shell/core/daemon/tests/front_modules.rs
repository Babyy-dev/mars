#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::os::unix::net::UnixDatagram;
use std::path::PathBuf;
use std::time::Duration;

use common::{Core, SHORT_WAIT, eventually, snap};
use mars_core_proto::Role;
use serde_json::json;

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("mars-core-front-{}-{name}", std::process::id()));
    common::remove_dir_if_present(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn door(core: &Core) -> impl Fn(&[&str]) + '_ {
    let sock = UnixDatagram::unbound().unwrap();
    move |words: &[&str]| {
        sock.send_to(words.join("\0").as_bytes(), core.front())
            .unwrap();
    }
}

#[test]
fn recording_follows_the_pidfile_and_counts() {
    let dir = scratch("record");
    let bin = scratch("record-bin");
    let core = Core::start_with(
        &["--modules", "record"],
        &[
            ("MARS_RECORD_DIR", dir.to_str().unwrap()),
            ("PATH", bin.to_str().unwrap()),
        ],
    );
    let send = door(&core);
    assert_eq!(snap(&core.socket(), "record")["on"], false);
    let start = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs_f64()
        - 65.0;
    std::fs::write(
        dir.join("wf-recorder.pid"),
        format!("{}\n", std::process::id()),
    )
    .unwrap();
    std::fs::write(dir.join("wf-recorder.start"), format!("{start}\n")).unwrap();
    send(&["send", "bar", "recording"]);
    eventually(SHORT_WAIT, || snap(&core.socket(), "record")["on"] == true);
    let text = snap(&core.socket(), "record")["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(text.starts_with("1:0"), "{text}");
    let mut gone = std::process::Command::new("true").spawn().unwrap();
    gone.wait().unwrap();
    std::fs::write(dir.join("wf-recorder.pid"), format!("{}\n", gone.id())).unwrap();
    eventually(Duration::from_secs(3), || {
        snap(&core.socket(), "record")["on"] == false
    });
    let mut c = core.client(Role::Ctl);
    let e = c.call("record.toggle", json!({})).unwrap().unwrap_err();
    assert_eq!(e.code, "unavailable", "{e:?}");
    common::remove_dir_if_present(&dir);
    common::remove_dir_if_present(&bin);
}

#[test]
fn setup_sheet_through_a_run() {
    let core = Core::start(&["--modules", "setup"]);
    let send = door(&core);
    let epoch = "1794600000";
    send(&[
        "send", "setup", "step", epoch, "Checking", "what", "changed",
    ]);
    eventually(SHORT_WAIT, || {
        snap(&core.socket(), "setup")["state"] == "running"
    });
    let s = snap(&core.socket(), "setup");
    assert_eq!(
        (s["text"].as_str(), s["sheet"].as_bool()),
        (Some("Checking what changed"), Some(true))
    );
    send(&["send", "setup", "pause", epoch]);
    eventually(SHORT_WAIT, || {
        snap(&core.socket(), "setup")["state"] == "paused"
    });
    assert_eq!(
        snap(&core.socket(), "setup")["sheet"],
        false,
        "the password prompt gets the screen"
    );
    send(&["send", "setup", "step", epoch, "Linking"]);
    eventually(SHORT_WAIT, || {
        snap(&core.socket(), "setup")["text"] == "Linking"
    });
    let mut ui = core.client(Role::Ui);
    ui.call("setup.dismiss", json!({})).unwrap().unwrap();
    let s = snap(&core.socket(), "setup");
    assert_eq!(
        (s["dismissed"].as_bool(), s["sheet"].as_bool()),
        (Some(true), Some(false))
    );
    send(&["open", "setup"]);
    eventually(SHORT_WAIT, || {
        snap(&core.socket(), "setup")["dismissed"] == false
    });
    send(&["send", "setup", "done", epoch]);
    eventually(SHORT_WAIT, || {
        snap(&core.socket(), "setup")["state"] == "done"
    });
    assert_eq!(snap(&core.socket(), "setup")["title"], "All set");
    eventually(Duration::from_secs(3), || {
        snap(&core.socket(), "setup")["sheet"] == false
    });
    send(&["send", "setup", "step", "1794600100", "Again"]);
    eventually(SHORT_WAIT, || {
        snap(&core.socket(), "setup")["title"] == "Refreshing your setup"
    });
}

fn pill(core: &Core) -> serde_json::Value {
    snap(&core.socket(), "dictate.pill")
}

#[test]
fn dictation_pill_and_its_undo() {
    let data = scratch("dictate");
    std::fs::create_dir_all(data.join("mars-dictate")).unwrap();
    std::fs::write(
        data.join("mars-dictate/words.tsv"),
        "# mine\njudy\tJudy\nbob\tBob\n",
    )
    .unwrap();
    let core = Core::start_with(
        &["--modules", "dictate"],
        &[("XDG_DATA_HOME", data.to_str().unwrap())],
    );
    let send = door(&core);
    send(&["send", "dictate", "state", "listening"]);
    for _ in 0..6 {
        send(&["send", "dictate", "level", "0.0003"]);
    }
    send(&["send", "dictate", "level", "0.05"]);
    send(&["send", "dictate", "live", "hello world"]);
    eventually(SHORT_WAIT, || pill(&core)["live"] == "hello world");
    assert_eq!(pill(&core)["mode"], "listening");
    let level = snap(&core.socket(), "dictate.level");
    assert!(
        level.as_f64().unwrap() > 0.5,
        "a voice well over the room: {level}"
    );
    send(&["send", "dictate", "done"]);
    eventually(SHORT_WAIT, || pill(&core)["mode"] == "done");
    eventually(SHORT_WAIT, || pill(&core)["mode"].is_null());
    send(&["send", "dictate", "learned", "judy", "Judy"]);
    eventually(SHORT_WAIT, || {
        pill(&core)["learned"] == json!({"heard": "judy", "meant": "Judy"})
    });
    let mut ui = core.client(Role::Ui);
    let r = ui
        .call(
            "dictate.undo_learned",
            json!({"heard": "judy", "meant": "Judy"}),
        )
        .unwrap()
        .unwrap();
    assert_eq!(r, json!({"forgotten": true}));
    assert_eq!(
        std::fs::read_to_string(data.join("mars-dictate/words.tsv")).unwrap(),
        "# mine\nbob\tBob\n"
    );
    assert_eq!(pill(&core)["message"]["text"], "Forgot “Judy”");
    let e = ui
        .call(
            "dictate.undo_learned",
            json!({"heard": "judy", "meant": "Judy"}),
        )
        .unwrap()
        .unwrap_err();
    assert_eq!(e.code, "not_found", "taken once");
    common::remove_dir_if_present(&data);
}
