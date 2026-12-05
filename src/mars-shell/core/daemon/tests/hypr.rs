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
const WRITE_GROUPS: &str = "eval mars_write_binding_groups(";
const BINDING_GROUPS: &str = "binding groups";
const APPLY: &str = "eval mars_apply_shortcuts()";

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
    if let Some(path) = request
        .strip_prefix(WRITE_GROUPS)
        .and_then(|quoted| quoted.strip_suffix(')'))
    {
        let path: String = serde_json::from_str(path).unwrap();
        let groups = queries[BINDING_GROUPS].as_str().unwrap_or_default();
        fs::write(path, groups).unwrap();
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
    let config = run.join("config").display().to_string();
    let mut variables = vec![
        ("XDG_RUNTIME_DIR", run.to_str().unwrap()),
        ("HYPRLAND_INSTANCE_SIGNATURE", SIGNATURE),
        ("XDG_CONFIG_HOME", config.as_str()),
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
        (
            "hypr.shortcut_set",
            json!({"id": "window.close", "keys": ["SUPER+q"]}),
        ),
        (
            "hypr.shortcut_add",
            json!({"name": "Music", "app": "spotify", "keys": []}),
        ),
        ("hypr.shortcut_remove", json!({"id": "mine.1"})),
        ("hypr.shortcut_reset", json!({"all": true})),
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

const SHORTCUT_GROUPS: &str = "\
SUPER+w\tWindows\tclose\tClose window\twindow.close\tdefault\tSUPER+w\t\t
SUPER+SHIFT+r\tShell\tsetup\tApply updates\tshell.apply-updates\tdefault\tSUPER+SHIFT+r\t\tkept
SUPER+code:10\tWorkspaces\t\tGo to workspace 1\tworkspace.go/1\tdefault\tSUPER+code:10\tworkspace.go\t
";
const STALE_LUA: &str = r#"return { keys = { ["window.close"] = { "SUPER+q" } } }"#;
const NOTHING_CHANGED: &str = "keys = {},";
const Q_KEYCODE: u32 = 24;
const R_KEYCODE: u32 = 27;

fn keyboard_desk() -> Value {
    json!({
        "workspaces": [], "monitors": [], "activewindow": {}, "binds": [],
        "getoption input:kb_rules": {"str": "evdev"},
        "getoption input:kb_model": {"str": "pc105"},
        "getoption input:kb_layout": {"str": "us"},
        "getoption input:kb_variant": {"str": ""},
        "getoption input:kb_options": {"str": ""},
        "binding groups": SHORTCUT_GROUPS,
    })
}

fn applies(requests: &Requests) -> usize {
    acts(requests)
        .iter()
        .filter(|request| *request == APPLY)
        .count()
}

fn user_file(run: &Path, name: &str) -> PathBuf {
    run.join("config/mars").join(name)
}

fn refusal(ui: &mut Client, verb: &str, args: &Value) -> String {
    let refused = ui.call(verb, args.clone()).unwrap().unwrap_err();
    assert_eq!(refused.code, "bad_request", "{verb} {args}");
    refused.msg
}

fn a_key_is_named_and_judged(ui: &mut Client) {
    let named = ui
        .call(
            "hypr.shortcut_name",
            json!({"id": "window.close", "modifiers": ["SUPER"], "keycode": Q_KEYCODE}),
        )
        .unwrap()
        .unwrap();
    assert_eq!(named["keys"], "SUPER+q");
    assert_eq!(named["caps"], json!(["Super", "Q"]));
    assert_eq!(named["refused"], Value::Null);
    let kept = ui
        .call(
            "hypr.shortcut_name",
            json!({"id": "window.close", "modifiers": ["SUPER", "SHIFT"], "keycode": R_KEYCODE}),
        )
        .unwrap()
        .unwrap();
    assert_eq!(kept["refused"], "kept");
    assert_eq!(kept["by"], "Apply updates");
}

fn wrong_asks_are_refused(ui: &mut Client) {
    for (verb, args) in [
        ("hypr.shortcut_name", json!({"modifiers": ["SUPER"]})),
        (
            "hypr.shortcut_name",
            json!({"modifiers": ["HYPER"], "keycode": 24}),
        ),
        ("hypr.shortcut_set", json!({"keys": ["SUPER+q"]})),
        ("hypr.shortcut_set", json!({"id": "window.close"})),
        (
            "hypr.shortcut_set",
            json!({"id": "window.close", "keys": [], "modifiers": "SUPER"}),
        ),
        (
            "hypr.shortcut_set",
            json!({"id": "workspace.go", "modifiers": ""}),
        ),
        (
            "hypr.shortcut_add",
            json!({"name": " ", "app": "spotify", "keys": []}),
        ),
        (
            "hypr.shortcut_add",
            json!({"name": "Music", "app": "spotify", "command": "spotify", "keys": []}),
        ),
        ("hypr.shortcut_add", json!({"name": "Music", "keys": []})),
        (
            "hypr.shortcut_add",
            json!({"name": "Music", "app": "a;b", "keys": []}),
        ),
        ("hypr.shortcut_reset", json!({})),
    ] {
        refusal(ui, verb, &args);
    }
}

fn asks_about_the_wrong_shortcut_are_refused(ui: &mut Client) {
    for (verb, args) in [
        ("hypr.shortcut_set", json!({"id": "no.such", "keys": []})),
        (
            "hypr.shortcut_set",
            json!({"id": "shell.apply-updates", "keys": []}),
        ),
        (
            "hypr.shortcut_set",
            json!({"id": "workspace.go/1", "keys": []}),
        ),
        (
            "hypr.shortcut_set",
            json!({"id": "workspace.go", "keys": []}),
        ),
        (
            "hypr.shortcut_set",
            json!({"id": "window.close", "modifiers": "ALT"}),
        ),
        ("hypr.shortcut_remove", json!({"id": "mine.9"})),
    ] {
        refusal(ui, verb, &args);
    }
    assert_eq!(
        refusal(
            ui,
            "hypr.shortcut_set",
            &json!({"id": "window.close", "keys": ["SUPER+SHIFT+r"]})
        ),
        "Super+Shift+R is kept for Apply updates."
    );
}

#[test]
fn shortcut_changes_are_written_and_applied() {
    let run = scratch("run-shortcuts");
    let requests = fake_hyprland(&run, keyboard_desk());
    let core = hypr_core(&run, &["--modules", "hypr"], &[]);
    let mut ui = core.client(Role::Ui);
    let listed = ui.call("hypr.bindings", json!({})).unwrap().unwrap();
    assert_eq!(listed["set_aside"], false);
    assert!(!listed["groups"].as_array().unwrap().is_empty());
    a_key_is_named_and_judged(&mut ui);
    wrong_asks_are_refused(&mut ui);
    asks_about_the_wrong_shortcut_are_refused(&mut ui);
    assert_eq!(applies(&requests), 0, "a refusal changes nothing");
    assert!(!user_file(&run, "shortcuts.toml").exists());
    assert!(
        !user_file(&run, "shortcuts.lua").exists(),
        "with neither file, start writes nothing"
    );
    let set = ui
        .call(
            "hypr.shortcut_set",
            json!({"id": "window.close", "keys": ["SUPER+Q"]}),
        )
        .unwrap()
        .unwrap();
    assert_eq!(set["set_aside"], false);
    let toml = fs::read_to_string(user_file(&run, "shortcuts.toml")).unwrap();
    assert!(toml.contains(r#""window.close" = ["SUPER+q"]"#), "{toml}");
    let lua = fs::read_to_string(user_file(&run, "shortcuts.lua")).unwrap();
    assert!(lua.contains(r#"["window.close"] = { "SUPER+q" }"#), "{lua}");
    assert_eq!(applies(&requests), 1);
    let added = ui
        .call(
            "hypr.shortcut_add",
            json!({"name": "Music", "app": "spotify", "keys": ["SUPER+ALT+m"]}),
        )
        .unwrap()
        .unwrap();
    assert_eq!(added["id"], "mine.1");
    ui.call("hypr.shortcut_reset", json!({"all": true}))
        .unwrap()
        .unwrap();
    let toml = fs::read_to_string(user_file(&run, "shortcuts.toml")).unwrap();
    assert!(!toml.contains("window.close"), "{toml}");
    assert!(
        toml.contains("spotify"),
        "reset all keeps added shortcuts: {toml}"
    );
    assert_eq!(applies(&requests), 3);
    drop(core);
    fs::remove_dir_all(run).ok();
}

fn set_aside(ui: &mut Client) -> Value {
    ui.call("hypr.bindings", json!({})).unwrap().unwrap()["set_aside"].clone()
}

#[test]
fn a_broken_shortcuts_file_is_set_aside_told_once_and_the_lua_emptied() {
    let run = scratch("run-shortcuts-broken");
    let requests = fake_hyprland(&run, keyboard_desk());
    fs::create_dir_all(run.join("config/mars")).unwrap();
    fs::write(user_file(&run, "shortcuts.toml"), "[keys").unwrap();
    fs::write(user_file(&run, "shortcuts.lua"), STALE_LUA).unwrap();
    let core = hypr_core(&run, &["--modules", "hypr"], &[]);
    let mut ui = core.client(Role::Ui);
    assert_eq!(set_aside(&mut ui), true);
    assert_eq!(set_aside(&mut ui), false, "told once");
    assert!(user_file(&run, "shortcuts.toml.broken").exists());
    assert!(!user_file(&run, "shortcuts.toml").exists());
    let lua = fs::read_to_string(user_file(&run, "shortcuts.lua")).unwrap();
    assert!(lua.contains(NOTHING_CHANGED), "{lua}");
    assert_eq!(applies(&requests), 1);
    fs::write(user_file(&run, "shortcuts.toml"), "[keys").unwrap();
    let set = ui
        .call(
            "hypr.shortcut_set",
            json!({"id": "window.close", "keys": []}),
        )
        .unwrap()
        .unwrap();
    assert_eq!(set["set_aside"], true, "an edit tells it too");
    assert_eq!(set_aside(&mut ui), false);
    drop(core);
    fs::remove_dir_all(run).ok();
}

#[test]
fn a_file_that_breaks_while_running_is_set_aside_and_applied_once() {
    let run = scratch("run-shortcuts-breaks");
    let requests = fake_hyprland(&run, keyboard_desk());
    let core = hypr_core(&run, &["--modules", "hypr"], &[]);
    let mut ui = core.client(Role::Ui);
    assert_eq!(set_aside(&mut ui), false);
    fs::create_dir_all(run.join("config/mars")).unwrap();
    fs::write(user_file(&run, "shortcuts.toml"), "[keys").unwrap();
    fs::write(user_file(&run, "shortcuts.lua"), STALE_LUA).unwrap();
    assert_eq!(set_aside(&mut ui), true);
    assert_eq!(set_aside(&mut ui), false, "told once");
    assert!(user_file(&run, "shortcuts.toml.broken").exists());
    assert!(!user_file(&run, "shortcuts.toml").exists());
    let lua = fs::read_to_string(user_file(&run, "shortcuts.lua")).unwrap();
    assert!(lua.contains(NOTHING_CHANGED), "{lua}");
    assert_eq!(applies(&requests), 1);
    fs::write(user_file(&run, "shortcuts.toml"), "[keys").unwrap();
    fs::write(user_file(&run, "shortcuts.lua"), STALE_LUA).unwrap();
    refusal(
        &mut ui,
        "hypr.shortcut_set",
        &json!({"id": "window.close", "keys": ["SUPER+SHIFT+r"]}),
    );
    let lua = fs::read_to_string(user_file(&run, "shortcuts.lua")).unwrap();
    assert!(
        lua.contains(NOTHING_CHANGED),
        "set aside before the refusal: {lua}"
    );
    assert!(!user_file(&run, "shortcuts.toml").exists());
    assert_eq!(applies(&requests), 2);
    assert_eq!(set_aside(&mut ui), true, "told by the next reply");
    drop(core);
    fs::remove_dir_all(run).ok();
}

#[test]
fn an_observing_core_reads_a_broken_file_as_empty_and_writes_nothing() {
    let run = scratch("run-shortcuts-broken-observed");
    let requests = fake_hyprland(&run, keyboard_desk());
    fs::create_dir_all(run.join("config/mars")).unwrap();
    fs::write(user_file(&run, "shortcuts.toml"), "[keys").unwrap();
    fs::write(user_file(&run, "shortcuts.lua"), STALE_LUA).unwrap();
    let core = hypr_core(&run, &["--modules", "hypr", "--observe"], &[]);
    let mut ui = core.client(Role::Ui);
    let listed = ui.call("hypr.bindings", json!({})).unwrap().unwrap();
    assert_eq!(listed["set_aside"], true);
    assert!(!listed["groups"].as_array().unwrap().is_empty());
    assert_eq!(set_aside(&mut ui), true, "still broken, so said again");
    assert_eq!(
        fs::read_to_string(user_file(&run, "shortcuts.toml")).unwrap(),
        "[keys"
    );
    assert_eq!(
        fs::read_to_string(user_file(&run, "shortcuts.lua")).unwrap(),
        STALE_LUA
    );
    assert!(!user_file(&run, "shortcuts.toml.broken").exists());
    assert_eq!(applies(&requests), 0);
    drop(core);
    fs::remove_dir_all(run).ok();
}

#[test]
fn a_lua_left_without_its_toml_is_emptied_at_start() {
    let run = scratch("run-shortcuts-orphan");
    let requests = fake_hyprland(&run, keyboard_desk());
    fs::create_dir_all(run.join("config/mars")).unwrap();
    fs::write(user_file(&run, "shortcuts.lua"), STALE_LUA).unwrap();
    let core = hypr_core(&run, &["--modules", "hypr"], &[]);
    eventually(Duration::from_secs(3), || applies(&requests) == 1);
    let lua = fs::read_to_string(user_file(&run, "shortcuts.lua")).unwrap();
    assert!(lua.contains(NOTHING_CHANGED), "{lua}");
    assert!(!user_file(&run, "shortcuts.toml").exists());
    drop(core);
    fs::remove_dir_all(run).ok();
}

#[test]
fn a_saved_file_is_rendered_and_applied_at_start() {
    let run = scratch("run-shortcuts-start");
    let requests = fake_hyprland(&run, keyboard_desk());
    fs::create_dir_all(run.join("config/mars")).unwrap();
    fs::write(
        user_file(&run, "shortcuts.toml"),
        "[keys]\n\"window.close\" = [\"SUPER+ALT+1\"]\n",
    )
    .unwrap();
    let core = hypr_core(&run, &["--modules", "hypr"], &[]);
    eventually(Duration::from_secs(3), || applies(&requests) == 1);
    let lua = fs::read_to_string(user_file(&run, "shortcuts.lua")).unwrap();
    assert!(
        lua.contains(r#"["window.close"] = { "SUPER+ALT+code:10" }"#),
        "spelled as the default on that key: {lua}"
    );
    let toml = fs::read_to_string(user_file(&run, "shortcuts.toml")).unwrap();
    assert!(toml.contains(r#"["SUPER+ALT+code:10"]"#), "{toml}");
    drop(core);
    let again = hypr_core(&run, &["--modules", "hypr"], &[]);
    let mut ui = again.client(Role::Ui);
    let listed = ui.call("hypr.bindings", json!({})).unwrap().unwrap();
    assert_eq!(listed["set_aside"], false);
    assert_eq!(
        applies(&requests),
        1,
        "an unchanged file is not applied again"
    );
    drop(again);
    fs::remove_dir_all(run).ok();
}
