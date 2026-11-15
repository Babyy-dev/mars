#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::env;
use std::fs;
use std::io::Read;
use std::io::Write;
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::path::PathBuf;
use std::process;
use std::sync::Arc;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;
use std::time::Instant;

use common::Core;
use common::eventually;
use common::snap;
use mars_core_proto::Role;
use mars_core_proto::client::Client;
use serde_json::Value;
use serde_json::json;

const SIGNATURE: &str = "SIG";
const REFUSED_WINDOW: &str = "0xbad";
const RUN_BINDING_AFTER: Duration = Duration::from_millis(150);

type Requests = Arc<Mutex<Vec<String>>>;

fn scratch(name: &str) -> PathBuf {
    let dir = env::temp_dir().join(format!("mars-core-hypr-{}-{name}", process::id()));
    fs::remove_dir_all(&dir).ok();
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn answer_to(request: &str, queries: &Value) -> String {
    if let Some(what) = request.strip_prefix("j/") {
        return queries[what].to_string();
    }
    if request.contains(REFUSED_WINDOW) {
        return "error: no such window".into();
    }
    "ok".into()
}

fn fake_hyprland(run: &Path, queries: Value) -> Requests {
    let dir = run.join("hypr").join(SIGNATURE);
    fs::create_dir_all(&dir).unwrap();
    let listener = UnixListener::bind(dir.join(".socket.sock")).unwrap();
    let requests = Requests::default();
    let seen = Arc::clone(&requests);
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut buffer = [0u8; 1024];
            let read = stream.read(&mut buffer).unwrap_or(0);
            let request = String::from_utf8_lossy(&buffer[..read]).to_string();
            stream
                .write_all(answer_to(&request, &queries).as_bytes())
                .ok();
            seen.lock().unwrap().push(request);
        }
    });
    requests
}

fn acts(requests: &Requests) -> Vec<String> {
    requests
        .lock()
        .unwrap()
        .iter()
        .filter(|request| !request.starts_with("j/"))
        .cloned()
        .collect()
}

fn hypr_core(run: &Path, args: &[&str], more: &[(&str, &str)]) -> Core {
    let mut variables = vec![
        ("XDG_RUNTIME_DIR", run.to_str().unwrap()),
        ("HYPRLAND_INSTANCE_SIGNATURE", SIGNATURE),
    ];
    variables.extend_from_slice(more);
    Core::start_with(args, &variables)
}

fn focus_requests_are_lua(ui: &mut Client, requests: &Requests) {
    ui.call("hypr.focus_window", json!({"address": "0x55d1a0"}))
        .unwrap()
        .unwrap();
    ui.call("hypr.focus_workspace", json!({"num": 3}))
        .unwrap()
        .unwrap();
    for wrong in ["0x", "55d1a0", "0x1' }) os.exit() --", ""] {
        let refused = ui
            .call("hypr.focus_window", json!({"address": wrong}))
            .unwrap()
            .unwrap_err();
        assert_eq!(refused.code, "bad_request", "{wrong}");
    }
    let failed = ui
        .call("hypr.focus_window", json!({"address": REFUSED_WINDOW}))
        .unwrap()
        .unwrap_err();
    assert_eq!(
        (failed.code.as_str(), failed.msg.as_str()),
        ("failed", "Hyprland: error: no such window")
    );
    assert_eq!(
        acts(requests),
        [
            "dispatch hl.dsp.focus({ window = 'address:0x55d1a0' })",
            "dispatch hl.dsp.focus({ workspace = '3' })",
            "dispatch hl.dsp.focus({ window = 'address:0xbad' })",
        ]
    );
}

fn a_binding_runs_once_the_launcher_left(ui: &mut Client, requests: &Requests) {
    let asked = Instant::now();
    ui.call("hypr.run_binding", json!({"keys": "SUPER+SHIFT+code:10"}))
        .unwrap()
        .unwrap();
    assert!(asked.elapsed() >= RUN_BINDING_AFTER);
    assert_eq!(
        acts(requests).last().unwrap(),
        r#"eval mars_run_binding("SUPER+SHIFT+code:10")"#
    );
}

#[test]
fn focus_and_bindings_go_to_hyprland_as_lua() {
    let run = scratch("run");
    let requests = fake_hyprland(
        &run,
        json!({"workspaces": [], "monitors": [], "activewindow": {}}),
    );
    let core = hypr_core(&run, &["--modules", "hypr"], &[]);
    let mut ui = core.client(Role::Ui);
    focus_requests_are_lua(&mut ui, &requests);
    a_binding_runs_once_the_launcher_left(&mut ui, &requests);
    let unknown = ui.call("hypr.reload", json!({})).unwrap().unwrap_err();
    assert_eq!(unknown.code, "unknown");
    drop(core);

    let sent_before = acts(&requests).len();
    let observing = hypr_core(&run, &["--modules", "hypr", "--observe"], &[]);
    let mut ui = observing.client(Role::Ui);
    for (verb, args) in [
        ("hypr.focus_window", json!({"address": "0x1"})),
        ("hypr.focus_workspace", json!({"num": 1})),
        ("hypr.run_binding", json!({"keys": "SUPER+Q"})),
    ] {
        assert_eq!(ui.call(verb, args).unwrap().unwrap_err().code, "denied");
    }
    assert_eq!(acts(&requests).len(), sent_before, "nothing sent");
    drop(observing);
    fs::remove_dir_all(run).ok();
}

const FIREFOX_ENTRY: &str = "[Desktop Entry]\nType=Application\nName=Firefox\nExec=sh\n";

fn desk(dir: &Path) -> Value {
    let apps = dir.join("data/applications");
    fs::create_dir_all(&apps).unwrap();
    fs::write(apps.join("firefox.desktop"), FIREFOX_ENTRY).unwrap();
    let project = dir.join("proj");
    fs::create_dir_all(&project).unwrap();
    let storage = dir.join("config/Code/User/workspaceStorage/a1");
    fs::create_dir_all(&storage).unwrap();
    let folder = format!("file://{}", project.display());
    fs::write(
        storage.join("workspace.json"),
        json!({"folder": folder}).to_string(),
    )
    .unwrap();
    json!({
        "clients": [
            {"address": "0xaaa", "class": "firefox", "initialClass": "firefox", "title": "Mozilla page",
             "mapped": true, "focusHistoryID": 1, "workspace": {"name": "2"}},
            {"address": "0xccc", "class": "code", "initialClass": "code",
             "title": "main.rs - proj - Visual Studio Code", "mapped": true, "focusHistoryID": 2,
             "workspace": {"name": "3"}},
        ],
        "binds": [{"modmask": 64, "key": "Q", "keycode": 0, "description": "Close window",
                   "has_description": true}],
        "workspaces": [], "monitors": [], "activewindow": {},
    })
}

fn enter(core: &Core, ui: &mut Client, generation: i64, text: &str) -> (String, Value) {
    ui.fire("launcher.query", json!({"gen": generation, "text": text}))
        .unwrap();
    eventually(Duration::from_secs(3), || {
        snap(&core.socket(), "launcher.results")["gen"] == generation
    });
    let row = snap(&core.socket(), "launcher.results")["rows"][0].clone();
    let did = ui
        .call(
            "launcher.activate",
            json!({"gen": generation, "row": row["id"]}),
        )
        .unwrap()
        .unwrap();
    (row["id"].as_str().unwrap().to_string(), did["do"].clone())
}

fn focus_step(address: &str) -> Value {
    json!({"steps": [{"do": "hypr.focus_window", "args": {"address": address}}]})
}

#[test]
fn the_launchers_windows_and_bindings_go_through_hyprland() {
    let run = scratch("run-launcher");
    let dir = scratch("desk");
    let requests = fake_hyprland(&run, desk(&dir));
    let path_in = |sub: &str| dir.join(sub).display().to_string();
    let (data, none, config, home) = (
        path_in("data"),
        path_in("none"),
        path_in("config"),
        path_in(""),
    );
    let core = hypr_core(
        &run,
        &["--modules", "launcher,hypr"],
        &[
            ("XDG_DATA_HOME", &data),
            ("XDG_DATA_DIRS", &none),
            ("XDG_CONFIG_HOME", &config),
            ("HOME", &home),
        ],
    );
    let mut ui = core.client(Role::Ui);
    ui.call("ui.shown", json!({"surfaces": ["launcher"]}))
        .unwrap()
        .unwrap();
    let project = format!("project:file://{}", dir.join("proj").display());
    assert_eq!(
        enter(&core, &mut ui, 1, "firefox"),
        ("app:firefox.desktop".to_string(), focus_step("0xaaa"))
    );
    assert_eq!(
        enter(&core, &mut ui, 2, "mozilla page"),
        ("window:0xaaa".to_string(), focus_step("0xaaa"))
    );
    assert_eq!(
        enter(&core, &mut ui, 3, "proj"),
        (project, focus_step("0xccc"))
    );
    let (id, _) = enter(&core, &mut ui, 4, "close window");
    assert_eq!(id, "shortcut:Close window");
    eventually(Duration::from_secs(3), || acts(&requests).len() == 4);
    assert_eq!(
        acts(&requests),
        [
            "dispatch hl.dsp.focus({ window = 'address:0xaaa' })",
            "dispatch hl.dsp.focus({ window = 'address:0xaaa' })",
            "dispatch hl.dsp.focus({ window = 'address:0xccc' })",
            r#"eval mars_run_binding("SUPER+q")"#,
        ]
    );
    drop(core);
    for folder in [run, dir] {
        fs::remove_dir_all(folder).ok();
    }
}
