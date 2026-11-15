#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use common::{Core, LONG_WAIT, eventually};
use mars_core_proto::Role;
use mars_core_proto::client::Client;
use serde_json::json;

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("mars-core-spawn-{}-{name}", std::process::id()));
    common::remove_dir_if_present(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn fake(bin: &Path, log: &Path, name: &str) {
    let script = format!(
        r#"#!/bin/sh
in=no; [ /proc/$$/fd/0 -ef /dev/null ] && in=null
o=no; [ /proc/$$/fd/1 -ef /dev/null ] && o=null
e=no; [ /proc/$$/fd/2 -ef /dev/null ] && e=null
f="{log}/{name}.$$"
{{
  printf 'prog={name}\n'
  for a in "$@"; do printf 'arg=%s\n' "$a"; done
  printf 'stdio=%s %s %s\n' "$in" "$o" "$e"
  printf 'cwd=%s\n' "$(pwd -P)"
  printf 'LD_PRELOAD=%s\n' "${{LD_PRELOAD-unset}}"
  printf 'PYTHONPATH=%s\n' "${{PYTHONPATH-unset}}"
  printf 'XDG_ACTIVATION_TOKEN=%s\n' "${{XDG_ACTIVATION_TOKEN-unset}}"
  printf 'DESKTOP_STARTUP_ID=%s\n' "${{DESKTOP_STARTUP_ID-unset}}"
  printf 'XDG_STATE_HOME=%s\n' "${{XDG_STATE_HOME-unset}}"
  printf 'XDG_CACHE_HOME=%s\n' "${{XDG_CACHE_HOME-unset}}"
  printf 'MARS_CORE_USER=%s\n' "${{MARS_CORE_USER_XDG_STATE_HOME-unset}}"
  printf 'pid=%s\n' "$$"
  read -r stat < /proc/$$/stat
  set -- $stat
  printf 'sid=%s\n' "$6"
  printf 'end=1\n'
}} > "$f"
"#,
        log = log.display()
    );
    let p = bin.join(name);
    std::fs::write(&p, script).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn starts(log: &Path) -> Vec<BTreeMap<String, String>> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(log).unwrap().flatten() {
        let text = std::fs::read_to_string(e.path()).unwrap_or_default();
        if !text.contains("end=1\n") {
            continue;
        }
        let mut m: BTreeMap<String, String> = BTreeMap::new();
        for line in text.lines() {
            let (k, v) = line.split_once('=').unwrap();
            match m.get_mut(k) {
                Some(old) if k == "arg" => {
                    old.push('\n');
                    old.push_str(v);
                }
                _ => {
                    m.insert(k.to_string(), v.to_string());
                }
            }
        }
        out.push(m);
    }
    out
}

#[track_caller]
fn started(log: &Path, prog: &str, args: &[&str]) -> BTreeMap<String, String> {
    let want = args.join("\n");
    let mut found = None;
    eventually(LONG_WAIT, || {
        found = starts(log).into_iter().find(|start| {
            start["prog"] == prog && start.get("arg").map_or("", String::as_str) == want
        });
        found.is_some()
    });
    let m = found.unwrap();
    std::fs::remove_file(log.join(format!("{prog}.{}", m["pid"]))).unwrap();
    m
}

#[track_caller]
fn reaped(pid: &str) {
    eventually(LONG_WAIT, || !Path::new(&format!("/proc/{pid}")).exists());
}

struct Dirs {
    home: PathBuf,
    user_state: PathBuf,
    log: PathBuf,
    work: PathBuf,
}

fn session_of(core: &Core) -> String {
    let pid = std::fs::read_to_string(core.dir.join("core.pid")).unwrap();
    std::fs::read_to_string(format!("/proc/{}/stat", pid.trim()))
        .unwrap()
        .split(' ')
        .nth(5)
        .unwrap()
        .to_string()
}

#[test]
fn what_each_command_starts_and_how() {
    let dirs = Dirs {
        home: scratch("home"),
        user_state: scratch("user-state"),
        log: scratch("log"),
        work: scratch("work"),
    };
    let bin = scratch("bin");
    for name in ["uwsm-app", "ghostty", "plain-tool"] {
        fake(&bin, &dirs.log, name);
    }
    let core = Core::start_with(
        &["--modules", "spawn"],
        &[
            ("PATH", bin.to_str().unwrap()),
            ("HOME", dirs.home.to_str().unwrap()),
            ("TERMINAL", "ghostty"),
            ("LD_PRELOAD", ""),
            ("PYTHONPATH", "/somewhere/python"),
            ("XDG_ACTIVATION_TOKEN", "stale"),
            ("DESKTOP_STARTUP_ID", "stale"),
            ("XDG_STATE_HOME", dirs.user_state.to_str().unwrap()),
        ],
    );
    let mut ui = core.client(Role::Ui);
    an_app_goes_through_uwsm_in_a_session_of_its_own(&mut ui, &dirs, &session_of(&core));
    links_open_through_xdg_open_as_apps(&mut ui, &dirs);
    terminals_and_app_actions_go_through_uwsm(&mut ui, &dirs);
    a_plain_tool_runs_as_it_is_in_its_folder(&mut ui, &dirs);
    what_cant_start_is_refused(&mut ui);
    thread::sleep(Duration::from_millis(200));
    assert!(
        starts(&dirs.log).is_empty(),
        "nothing else started: {:?}",
        starts(&dirs.log)
    );
    drop(core);
    for dir in [dirs.home, dirs.user_state, dirs.log, bin, dirs.work] {
        common::remove_dir_if_present(&dir);
    }
}

fn an_app_goes_through_uwsm_in_a_session_of_its_own(ui: &mut Client, dirs: &Dirs, core_sid: &str) {
    assert_eq!(
        ui.call("spawn.cmd", json!({"argv": ["pavucontrol"], "app": true}))
            .unwrap()
            .unwrap(),
        json!({})
    );
    let start = started(&dirs.log, "uwsm-app", &["--", "pavucontrol"]);
    assert_eq!(start["stdio"], "null null null");
    assert_eq!(start["sid"], start["pid"], "a session of its own (setsid)");
    assert_ne!(start["sid"], core_sid);
    assert_eq!(
        start["cwd"],
        std::fs::canonicalize(&dirs.home).unwrap().to_str().unwrap(),
        "in the home folder"
    );
    assert_eq!(
        (start["LD_PRELOAD"].as_str(), start["PYTHONPATH"].as_str()),
        ("unset", "unset")
    );
    assert_eq!(
        (
            start["XDG_ACTIVATION_TOKEN"].as_str(),
            start["DESKTOP_STARTUP_ID"].as_str()
        ),
        ("unset", "unset"),
        "no stale token"
    );
    assert_eq!(
        start["XDG_STATE_HOME"],
        dirs.user_state.to_str().unwrap(),
        "the user's own, not core's scratch"
    );
    let user_cache = std::env::var("XDG_CACHE_HOME").unwrap_or_else(|_| "unset".into());
    assert_eq!(start["XDG_CACHE_HOME"], user_cache);
    assert_eq!(start["MARS_CORE_USER"], "unset");
    reaped(&start["pid"]);
}

fn links_open_through_xdg_open_as_apps(ui: &mut Client, dirs: &Dirs) {
    ui.call(
        "spawn.cmd",
        json!({"argv": ["xdg-open", "https://example.org/a?b=c&d"], "app": true}),
    )
    .unwrap()
    .unwrap();
    started(
        &dirs.log,
        "uwsm-app",
        &["--", "xdg-open", "https://example.org/a?b=c&d"],
    );
    ui.call(
        "spawn.open",
        json!({"uri": "https://calendar.google.com/calendar/r/settings", "token": "tok-1"}),
    )
    .unwrap()
    .unwrap();
    let start = started(
        &dirs.log,
        "uwsm-app",
        &[
            "--",
            "xdg-open",
            "https://calendar.google.com/calendar/r/settings",
        ],
    );
    assert_eq!(start["XDG_ACTIVATION_TOKEN"], "tok-1", "the ui's token");
}

fn terminals_and_app_actions_go_through_uwsm(ui: &mut Client, dirs: &Dirs) {
    ui.call("spawn.cmd", json!({"argv": ["btop"], "terminal": true}))
        .unwrap()
        .unwrap();
    started(&dirs.log, "uwsm-app", &["--", "ghostty", "-e", "btop"]);
    ui.call(
        "spawn.app",
        json!({"desktop_id": "firefox.desktop", "action": "new-window"}),
    )
    .unwrap()
    .unwrap();
    started(&dirs.log, "uwsm-app", &["--", "firefox.desktop:new-window"]);
}

fn a_plain_tool_runs_as_it_is_in_its_folder(ui: &mut Client, dirs: &Dirs) {
    ui.call(
        "spawn.cmd",
        json!({"argv": ["plain-tool", "a b", ""], "cwd": dirs.work.to_str().unwrap()}),
    )
    .unwrap()
    .unwrap();
    let start = started(&dirs.log, "plain-tool", &["a b", ""]);
    assert_eq!(
        start["cwd"],
        std::fs::canonicalize(&dirs.work).unwrap().to_str().unwrap()
    );
    assert_eq!(start["sid"], start["pid"]);
    reaped(&start["pid"]);
}

fn what_cant_start_is_refused(ui: &mut Client) {
    let error = ui
        .call("spawn.cmd", json!({"argv": ["not-there"]}))
        .unwrap()
        .unwrap_err();
    assert_eq!(
        (error.code.as_str(), error.msg.as_str()),
        ("failed", "not-there: No such file or directory")
    );
    let error = ui
        .call(
            "spawn.cmd",
            json!({"argv": ["plain-tool"], "cwd": "/no/such/folder"}),
        )
        .unwrap()
        .unwrap_err();
    assert_eq!(error.code, "bad_request");
    assert_eq!(
        ui.call("spawn.cmd", json!({"argv": []}))
            .unwrap()
            .unwrap_err()
            .code,
        "bad_request"
    );
}

#[test]
fn without_uwsm_app_programs_start_as_they_are() {
    let home = scratch("home2");
    let log = scratch("log2");
    let bin = scratch("bin2");
    for name in ["pavucontrol", "my-term", "xdg-open"] {
        fake(&bin, &log, name);
    }
    let core = Core::start_with(
        &["--modules", "spawn"],
        &[
            ("PATH", bin.to_str().unwrap()),
            ("HOME", home.to_str().unwrap()),
            ("TERMINAL", "my-term"),
        ],
    );
    let mut ui = core.client(Role::Ui);
    ui.call("spawn.cmd", json!({"argv": ["pavucontrol"], "app": true}))
        .unwrap()
        .unwrap();
    let m = started(&log, "pavucontrol", &[]);
    assert_eq!(
        (m["stdio"].as_str(), m["sid"].as_str()),
        ("null null null", m["pid"].as_str())
    );
    ui.call("spawn.cmd", json!({"argv": ["btop"], "terminal": true}))
        .unwrap()
        .unwrap();
    started(&log, "my-term", &["-e", "btop"]);
    ui.call("spawn.open", json!({"uri": "file:///tmp/x y"}))
        .unwrap()
        .unwrap();
    started(&log, "xdg-open", &["file:///tmp/x y"]);
    drop(core);
    for d in [home, log, bin] {
        common::remove_dir_if_present(&d);
    }
}

#[test]
fn observe_mode_starts_nothing() {
    let log = scratch("log3");
    let bin = scratch("bin3");
    for name in ["uwsm-app", "pavucontrol", "ghostty", "xdg-open"] {
        fake(&bin, &log, name);
    }
    let core = Core::start_with(
        &["--modules", "spawn", "--observe"],
        &[("PATH", bin.to_str().unwrap())],
    );
    let mut ui = core.client(Role::Ui);
    for (verb, args) in [
        ("spawn.cmd", json!({"argv": ["pavucontrol"], "app": true})),
        ("spawn.cmd", json!({"argv": ["btop"], "terminal": true})),
        (
            "spawn.cmd",
            json!({"argv": ["xdg-open", "https://example.org"]}),
        ),
        ("spawn.open", json!({"uri": "https://example.org"})),
        ("spawn.app", json!({"desktop_id": "firefox.desktop"})),
        ("spawn.cmd", json!({})),
    ] {
        assert_eq!(
            ui.call(verb, args).unwrap().unwrap_err().code,
            "denied",
            "{verb}"
        );
    }
    thread::sleep(Duration::from_millis(300));
    assert_eq!(
        std::fs::read_dir(&log).unwrap().count(),
        0,
        "nothing started"
    );
    drop(core);
    for d in [log, bin] {
        common::remove_dir_if_present(&d);
    }
}
