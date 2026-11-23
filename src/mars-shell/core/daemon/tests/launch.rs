#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::env;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::fs::symlink;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use common::user_manager::{FakeUserManager, ScopeStop};
use common::{Core, LONG_WAIT, eventually, snap};
use mars_core_proto::Role;
use mars_core_proto::client::Client;
use rustix::process::{Pid, Signal, kill_process};
use serde_json::{Value, json};

const SIGNATURE: &str = "SIG";
const APP_ENTRY: &str = "[Desktop Entry]
Type=Application
Name=Slow App
Exec=slow-app %u
MimeType=x-scheme-handler/mars-test;
";
const SLOW_APP: &str = "#!/bin/sh\necho \"$@\" > \"$HOME/opened\"\nexec sleep 30\n";
const LINK: &str = "mars-test://example/a?b=c";
const NO_DISPLAY: &str = "mars-test-no-display";

type Lines = Arc<Mutex<Vec<String>>>;
type Listeners = Arc<Mutex<Vec<UnixStream>>>;

struct FakeHyprland {
    requests: Lines,
    event_readers: Listeners,
}

impl FakeHyprland {
    fn start(run: &Path) -> FakeHyprland {
        let dir = run.join("hypr").join(SIGNATURE);
        fs::create_dir_all(&dir).unwrap();
        let queries = UnixListener::bind(dir.join(".socket.sock")).unwrap();
        let events = UnixListener::bind(dir.join(".socket2.sock")).unwrap();
        let requests = Lines::default();
        let event_readers = Listeners::default();
        let seen = Arc::clone(&requests);
        thread::spawn(move || {
            for mut stream in queries.incoming().flatten() {
                let mut buffer = [0u8; 4096];
                let read = stream.read(&mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]).to_string();
                let answer = if request.starts_with("j/") {
                    "[]"
                } else {
                    "ok"
                };
                stream.write_all(answer.as_bytes()).ok();
                seen.lock().unwrap().push(request);
            }
        });
        let readers = Arc::clone(&event_readers);
        thread::spawn(move || {
            for stream in events.incoming().flatten() {
                readers.lock().unwrap().push(stream);
            }
        });
        FakeHyprland {
            requests,
            event_readers,
        }
    }

    fn send_events(&self, lines: &[String]) {
        eventually(LONG_WAIT, || !self.event_readers.lock().unwrap().is_empty());
        for reader in self.event_readers.lock().unwrap().iter_mut() {
            for line in lines {
                writeln!(reader, "{line}").unwrap();
            }
        }
    }

    fn evals(&self) -> Vec<String> {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .filter(|request| request.starts_with("eval "))
            .cloned()
            .collect()
    }
}

static NEXT_DESK: AtomicUsize = AtomicUsize::new(0);

fn scratch(desk: usize, name: &str) -> PathBuf {
    let dir = env::temp_dir().join(format!("mars-core-launch-{}-{desk}-{name}", process::id()));
    common::remove_dir_if_present(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

struct Desk {
    dirs: Vec<PathBuf>,
    hyprland: FakeHyprland,
    manager: FakeUserManager,
    core: Core,
}

impl Desk {
    fn new() -> Desk {
        let desk = NEXT_DESK.fetch_add(1, Ordering::Relaxed);
        let (run, bin, data, home) = (
            scratch(desk, "run"),
            scratch(desk, "bin"),
            scratch(desk, "data"),
            scratch(desk, "home"),
        );
        let app = bin.join("slow-app");
        fs::write(&app, SLOW_APP).unwrap();
        fs::set_permissions(&app, fs::Permissions::from_mode(0o755)).unwrap();
        symlink("/usr/bin/sleep", bin.join("sleep")).unwrap();
        let applications = data.join("applications");
        fs::create_dir_all(&applications).unwrap();
        fs::write(applications.join("slow-app.desktop"), APP_ENTRY).unwrap();
        let hyprland = FakeHyprland::start(&run);
        let manager = FakeUserManager::start();
        let path = bin.display().to_string();
        let core = Core::start_with(
            &["--modules", "spawn,launch,hypr"],
            &[
                ("PATH", &path),
                ("HOME", home.to_str().unwrap()),
                ("XDG_RUNTIME_DIR", run.to_str().unwrap()),
                ("HYPRLAND_INSTANCE_SIGNATURE", SIGNATURE),
                ("XDG_CURRENT_DESKTOP", "Hyprland"),
                ("XDG_DATA_HOME", home.join("no-data").to_str().unwrap()),
                ("XDG_CONFIG_HOME", home.join("config").to_str().unwrap()),
                ("XDG_CONFIG_DIRS", home.join("etc").to_str().unwrap()),
                ("WAYLAND_DISPLAY", NO_DISPLAY),
                ("DISPLAY", NO_DISPLAY),
                ("XDG_DATA_DIRS", data.to_str().unwrap()),
                ("DBUS_SESSION_BUS_ADDRESS", manager.address()),
            ],
        );
        Desk {
            dirs: vec![run, bin, data, home],
            hyprland,
            manager,
            core,
        }
    }

    fn launch(&self, ui: &mut Client) -> (String, String, u32) {
        let before = self.manager.scopes().len();
        ui.call("spawn.app", json!({"desktop_id": "slow-app.desktop"}))
            .unwrap()
            .unwrap();
        let mut row = Value::Null;
        eventually(LONG_WAIT, || {
            row = snap(&self.core.socket(), "launch")
                .as_array()
                .and_then(|rows| rows.last().cloned())
                .unwrap_or_default();
            row["id"].is_string() && self.manager.scopes().len() > before
        });
        let scope = self.manager.scopes()[before].clone();
        assert_eq!(row["pid"], scope.pid);
        (
            row["id"].as_str().unwrap().to_string(),
            scope.unit,
            scope.pid,
        )
    }

    fn cancel(&self, token: &str) {
        self.hyprland.send_events(&[
            format!("hyprskeleton>>released,{token}"),
            format!("hyprskeleton>>cancelled,{token}"),
        ]);
    }

    fn launches(&self) -> Vec<Value> {
        snap(&self.core.socket(), "launch")
            .as_array()
            .cloned()
            .unwrap_or_default()
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        for dir in &self.dirs {
            common::remove_dir_if_present(dir);
        }
    }
}

fn running(pid: u32) -> bool {
    fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| {
        !stat
            .rsplit_once(") ")
            .is_some_and(|(_, rest)| rest.starts_with('Z'))
    })
}

#[test]
fn a_cancelled_launch_stops_its_scope_and_ends() {
    let desk = Desk::new();
    let mut ui = desk.core.client(Role::Ui);

    let (token, unit, pid) = desk.launch(&mut ui);
    assert!(running(pid));
    let evals_before_cancel = desk.hyprland.evals().len();
    assert!(
        desk.hyprland.evals()[0].contains("p.reserve("),
        "{:?}",
        desk.hyprland.evals()
    );
    desk.cancel(&token);
    eventually(LONG_WAIT, || desk.launches().is_empty());
    eventually(LONG_WAIT, || !desk.manager.stops().is_empty());
    assert_eq!(
        desk.manager.stops(),
        [ScopeStop {
            unit,
            mode: "replace".into()
        }]
    );
    eventually(LONG_WAIT, || !running(pid));
    assert_eq!(
        desk.hyprland.evals().len(),
        evals_before_cancel,
        "the plugin let the slot go itself: {:?}",
        desk.hyprland.evals()
    );

    let (token, unit, pid) = desk.launch(&mut ui);
    desk.manager.collect(&unit);
    desk.cancel(&token);
    eventually(LONG_WAIT, || desk.launches().is_empty());
    eventually(LONG_WAIT, || desk.manager.stops().len() == 2);
    assert_eq!(desk.manager.stops()[1].unit, unit);
    assert!(
        !desk.core.log().contains("not stopped"),
        "a scope already gone is not a failure: {}",
        desk.core.log()
    );
    kill_process(Pid::from_raw(pid.cast_signed()).unwrap(), Signal::TERM).unwrap();
}

#[test]
fn a_link_opens_in_its_default_app_with_a_placeholder() {
    let desk = Desk::new();
    let mut ui = desk.core.client(Role::Ui);
    let opened = desk.dirs[3].join("opened");

    ui.call("spawn.open", json!({"uri": LINK}))
        .unwrap()
        .unwrap();
    eventually(LONG_WAIT, || desk.launches().len() == 1 && opened.exists());
    let scope = desk.manager.scopes()[0].clone();
    assert!(
        scope.unit.starts_with("app-Hyprland-slow\\x2dapp-"),
        "{}",
        scope.unit
    );
    let row = &desk.launches()[0];
    assert_eq!(row["desktop_id"], "slow-app.desktop");
    assert_eq!(row["pid"], scope.pid);
    eventually(LONG_WAIT, || {
        fs::read_to_string(&opened).is_ok_and(|text| text.trim() == LINK)
    });
    kill_process(
        Pid::from_raw(scope.pid.cast_signed()).unwrap(),
        Signal::TERM,
    )
    .unwrap();
}

#[test]
fn an_app_another_launcher_started_gets_a_placeholder_that_cancels() {
    let desk = Desk::new();
    let mut ui = desk.core.client(Role::Ui);
    let (_, _, own_pid) = desk.launch(&mut ui);
    let mut elsewhere = Command::new("/usr/bin/sleep").arg("30").spawn().unwrap();
    let pid = elsewhere.id();

    for unit in [
        format!("app-glib-nothing\\x2dinstalled-{pid}.scope"),
        format!("app-ghostty-transient-{pid}.scope"),
    ] {
        desk.manager.start_scope_elsewhere(&unit, pid);
    }
    let unit = format!("app-glib-slow\\x2dapp-{pid}.scope");
    desk.manager.start_scope_elsewhere(&unit, pid);
    let mut rows = Vec::new();
    eventually(LONG_WAIT, || {
        rows = desk.launches();
        rows.iter().any(|row| row["pid"] == pid)
    });
    assert_eq!(rows.len(), 2, "one row for each launch: {rows:?}");
    let row = rows.iter().find(|row| row["pid"] == pid).unwrap();
    assert_eq!(row["desktop_id"], "slow-app.desktop");

    desk.cancel(row["id"].as_str().unwrap());
    eventually(LONG_WAIT, || {
        desk.manager.stops().iter().any(|stop| stop.unit == unit)
    });
    elsewhere.wait().unwrap();
    eventually(LONG_WAIT, || desk.launches().len() == 1);
    kill_process(Pid::from_raw(own_pid.cast_signed()).unwrap(), Signal::TERM).unwrap();
}

#[test]
fn a_process_glib_starts_moves_into_its_entrys_scope_and_gets_a_placeholder() {
    let desk = Desk::new();
    let mut ctl = desk.core.client(Role::Ctl);
    let mut started = Command::new("/usr/bin/sleep").arg("30").spawn().unwrap();
    let pid = started.id();
    let entry = desk.dirs[2].join("applications").join("slow-app.desktop");

    ctl.call("spawn.adopt", json!({"pid": pid, "desktop_file": entry}))
        .unwrap()
        .unwrap();
    let scopes = desk.manager.scopes();
    assert_eq!(scopes.len(), 1, "{scopes:?}");
    assert!(
        scopes[0].unit.starts_with("app-Hyprland-slow\\x2dapp-"),
        "{}",
        scopes[0].unit
    );
    assert_eq!(scopes[0].pid, pid);
    assert_eq!(scopes[0].slice, "app-graphical.slice");
    assert_eq!(
        scopes[0].source_path.as_deref(),
        Some(entry.to_str().unwrap())
    );
    eventually(LONG_WAIT, || {
        desk.launches()
            .iter()
            .any(|row| row["pid"] == pid && row["desktop_id"] == "slow-app.desktop")
    });
    eventually(LONG_WAIT, || {
        desk.hyprland
            .evals()
            .iter()
            .any(|eval| eval.contains("p.reserve("))
    });
    assert!(running(pid), "core never runs or stops what it adopts");
    started.kill().unwrap();
    started.wait().unwrap();
}

#[test]
fn an_adoption_core_cant_place_is_refused_and_moves_nothing() {
    let desk = Desk::new();
    let mut ctl = desk.core.client(Role::Ctl);
    let mut started = Command::new("/usr/bin/sleep").arg("30").spawn().unwrap();
    let pid = started.id();
    let unknown = desk.dirs[2].join("applications").join("unknown.desktop");
    let entry = desk.dirs[2].join("applications").join("slow-app.desktop");
    let mut gone = Command::new("/usr/bin/true").spawn().unwrap();
    gone.wait().unwrap();

    for (args, code) in [
        (json!({"pid": gone.id(), "desktop_file": entry}), "failed"),
        (json!({"pid": pid, "desktop_file": unknown}), "not_found"),
        (
            json!({"pid": pid, "desktop_file": "slow-app.desktop"}),
            "bad_request",
        ),
        (json!({"pid": 0, "desktop_file": unknown}), "bad_request"),
        (json!({"desktop_file": unknown}), "bad_request"),
    ] {
        let refused = ctl.call("spawn.adopt", args.clone()).unwrap().unwrap_err();
        assert_eq!(refused.code, code, "{args}: {refused}");
    }
    assert!(desk.manager.scopes().is_empty());
    assert!(desk.launches().is_empty());
    started.kill().unwrap();
    started.wait().unwrap();
}
