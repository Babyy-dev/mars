#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::env;
use std::fs;
use std::io::Read;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::path::PathBuf;
use std::process;
use std::process::Child;
use std::process::Command;
use std::sync::Arc;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use common::Core;
use common::eventually;
use common::snap;
use mars_core_proto::Role;
use mars_core_proto::client::Client;
use serde_json::Value;
use serde_json::json;

const SIGNATURE: &str = "SIG";
const NO_SUCH_PID: i64 = 4_000_000;
const DONE_AGO_MS: i64 = 60_000;

type Requests = Arc<Mutex<Vec<String>>>;

fn scratch(name: &str) -> PathBuf {
    let dir = env::temp_dir().join(format!("mars-core-claude-act-{}-{name}", process::id()));
    common::remove_dir_if_present(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn now_ms() -> i64 {
    i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
}

fn fake_hyprland(run: &Path, clients: &Value) -> Requests {
    let dir = run.join("hypr").join(SIGNATURE);
    fs::create_dir_all(&dir).unwrap();
    let listener = UnixListener::bind(dir.join(".socket.sock")).unwrap();
    let requests = Requests::default();
    let seen = Arc::clone(&requests);
    let clients_file = run.join("clients.json");
    fs::write(&clients_file, clients.to_string()).unwrap();
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut buffer = [0u8; 1024];
            let read = stream.read(&mut buffer).unwrap_or(0);
            let request = String::from_utf8_lossy(&buffer[..read]).to_string();
            let answer = if request == "j/clients" {
                fs::read_to_string(&clients_file).unwrap()
            } else {
                "ok".to_string()
            };
            stream.write_all(answer.as_bytes()).ok();
            seen.lock().unwrap().push(request);
        }
    });
    requests
}

fn dispatched(requests: &Requests) -> Vec<String> {
    requests
        .lock()
        .unwrap()
        .iter()
        .filter(|request| request.starts_with("dispatch"))
        .cloned()
        .collect()
}

fn fake_code(bin: &Path, log: &Path) {
    fs::create_dir_all(bin).unwrap();
    let program = bin.join("code");
    fs::write(
        &program,
        format!("#!/bin/sh\necho \"$@\" >> {}\n", log.display()),
    )
    .unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
}

fn proc_start(pid: u32) -> String {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    stat.rsplit_once(')')
        .unwrap()
        .1
        .split_whitespace()
        .nth(19)
        .unwrap()
        .to_string()
}

fn write_session(sessions: &Path, child: &Child, id: &str, entrypoint: &str, status_at: i64) {
    let file = json!({"pid": child.id(), "sessionId": id, "cwd": "/home/someone/proj",
        "startedAt": 1_700_000_000_000_i64, "procStart": proc_start(child.id()),
        "kind": "interactive", "entrypoint": entrypoint, "status": "idle",
        "statusUpdatedAt": status_at});
    fs::write(
        sessions.join(format!("{}.json", child.id())),
        file.to_string(),
    )
    .unwrap();
}

fn write_title(config: &Path, id: &str, title: &str) {
    let folder = config.join("projects/-home-someone-proj");
    fs::create_dir_all(&folder).unwrap();
    let line = json!({"type": "ai-title", "aiTitle": title});
    fs::write(folder.join(format!("{id}.jsonl")), format!("{line}\n")).unwrap();
}

fn sleeper() -> Child {
    Command::new("sleep").arg("60").spawn().unwrap()
}

fn clients(terminal_pid: u32) -> Value {
    json!([
        {"address": "0xa1", "class": "code", "title": "other · main.rs", "pid": NO_SUCH_PID,
         "focusHistoryID": 0},
        {"address": "0xa2", "class": "Code", "title": "proj · Fix the login test",
         "pid": NO_SUCH_PID, "focusHistoryID": 3},
        {"address": "0xa3", "class": "code", "title": "proj [SSH: devbox] · Fix the login test",
         "pid": NO_SUCH_PID, "focusHistoryID": 1},
        {"address": "0xb1", "class": "ghostty", "title": "claude", "pid": terminal_pid,
         "focusHistoryID": 2},
    ])
}

fn call(ui: &mut Client, verb: &str, args: Value) -> Result<Value, String> {
    ui.call(verb, args).unwrap().map_err(|error| error.code)
}

fn code_calls(log: &Path) -> Vec<String> {
    fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(String::from)
        .collect()
}

fn unseen_of(core: &Core, id: &str) -> Option<bool> {
    let rows = snap(&core.socket(), "claude.sessions");
    let row = rows.as_array()?.iter().find(|row| row["id"] == id)?;
    row["unseen"].as_bool()
}

fn read_seen(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn jump_focuses_the_sessions_window_and_seen_is_kept_in_its_file() {
    let home = scratch("home");
    let run = home.join("run");
    let config = home.join("claude");
    let sessions = config.join("sessions");
    let bin = home.join("bin");
    let log = home.join("code.log");
    fs::create_dir_all(&sessions).unwrap();
    fs::create_dir_all(&run).unwrap();
    fake_code(&bin, &log);
    let (mut editor, mut terminal) = (sleeper(), sleeper());
    let done_at = now_ms() - DONE_AGO_MS;
    write_session(&sessions, &editor, "s-editor", "claude-vscode", done_at);
    write_session(&sessions, &terminal, "s-terminal", "cli", done_at);
    write_title(&config, "s-editor", "Fix the login test");
    let requests = fake_hyprland(&run, &clients(process::id()));
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let core = Core::start_with(
        &["--modules", "claude", "--allow", "claude"],
        &[
            ("CLAUDE_CONFIG_DIR", config.to_str().unwrap()),
            ("XDG_RUNTIME_DIR", run.to_str().unwrap()),
            ("HYPRLAND_INSTANCE_SIGNATURE", SIGNATURE),
            ("HOME", "/home/someone"),
            ("PATH", &path),
        ],
    );
    eventually(Duration::from_secs(3), || {
        unseen_of(&core, "s-editor") == Some(true) && unseen_of(&core, "s-terminal") == Some(true)
    });
    let mut ui = core.client(Role::Ui);

    jump_finds_each_kind_of_window(&mut ui, &requests, &log);
    seen_is_kept_in_its_file(
        &core,
        &mut ui,
        &run.join("mars-shell/claude-seen.json"),
        done_at,
    );
    drop(core);

    observing_core_refuses(&run, &config, &requests);
    editor.kill().unwrap();
    terminal.kill().unwrap();
    editor.wait().unwrap();
    terminal.wait().unwrap();
    common::remove_dir_if_present(&home);
}

fn seen_is_kept_in_its_file(core: &Core, ui: &mut Client, seen: &Path, done_at: i64) {
    call(
        ui,
        "claude.mark_seen",
        json!({"ids": ["s-editor", "nobody"]}),
    )
    .unwrap();
    assert_eq!(
        read_seen(seen),
        json!({"s-editor": done_at as f64 / 1000.0})
    );
    eventually(Duration::from_secs(2), || {
        unseen_of(core, "s-editor") == Some(false) && unseen_of(core, "s-terminal") == Some(true)
    });
    call(ui, "claude.mark_seen", json!({"ids": ["s-terminal"]})).unwrap();
    assert_eq!(read_seen(seen).as_object().unwrap().len(), 2);
    assert_eq!(
        call(ui, "claude.mark_seen", json!({})).unwrap_err(),
        "bad_request"
    );
    assert_eq!(read_seen(seen).as_object().unwrap().len(), 2);
    assert_eq!(
        call(ui, "claude.mark_seen", json!({})).unwrap_err(),
        "bad_request"
    );
    call(ui, "claude.later", json!({})).unwrap();
}

fn observing_core_refuses(run: &Path, config: &Path, requests: &Requests) {
    let before = dispatched(requests).len();
    let observing = Core::start_with(
        &["--modules", "claude", "--observe"],
        &[
            ("CLAUDE_CONFIG_DIR", config.to_str().unwrap()),
            ("XDG_RUNTIME_DIR", run.to_str().unwrap()),
            ("HYPRLAND_INSTANCE_SIGNATURE", SIGNATURE),
        ],
    );
    let mut ui = observing.client(Role::Ui);
    for (verb, args) in [
        ("claude.jump", json!({"id": "s-editor"})),
        ("claude.mark_seen", json!({"ids": ["s-editor"]})),
        ("claude.later", json!({})),
    ] {
        assert_eq!(call(&mut ui, verb, args).unwrap_err(), "denied", "{verb}");
    }
    assert_eq!(dispatched(requests).len(), before);
    drop(observing);
}

fn jump_finds_each_kind_of_window(ui: &mut Client, requests: &Requests, log: &Path) {
    let found = call(ui, "claude.jump", json!({"id": "s-editor"})).unwrap();
    assert_eq!(found, json!({"found": true}));
    assert_eq!(
        dispatched(requests),
        ["dispatch hl.dsp.focus({ window = 'address:0xa2' })"],
        "the local window showing the chat, not the Remote-SSH one or the other folder"
    );
    eventually(Duration::from_secs(2), || code_calls(log).len() == 1);
    assert_eq!(
        code_calls(log),
        ["--open-url vscode://anthropic.claude-code/open?session=s-editor"]
    );

    let found = call(ui, "claude.jump", json!({"id": "s-terminal"})).unwrap();
    assert_eq!(found, json!({"found": true}));
    assert_eq!(
        dispatched(requests).last().unwrap(),
        "dispatch hl.dsp.focus({ window = 'address:0xb1' })",
        "the terminal whose process is the session's ancestor"
    );
    assert_eq!(code_calls(log).len(), 1, "a terminal session sends no link");

    let missed = call(ui, "claude.jump", json!({"id": "nobody"})).unwrap();
    assert_eq!(missed, json!({"found": false}));
    assert_eq!(dispatched(requests).len(), 2);
}

type EventStreams = Arc<Mutex<Vec<UnixStream>>>;

fn fake_event_socket(run: &Path) -> EventStreams {
    let listener =
        UnixListener::bind(run.join("hypr").join(SIGNATURE).join(".socket2.sock")).unwrap();
    let streams = EventStreams::default();
    let kept = Arc::clone(&streams);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            kept.lock().unwrap().push(stream);
        }
    });
    streams
}

fn say(streams: &EventStreams, line: &str) {
    for stream in streams.lock().unwrap().iter_mut() {
        stream.write_all(format!("{line}\n").as_bytes()).unwrap();
    }
}

fn fake_ssh(bin: &Path, log: &Path, session_file: &Value, transcript_lines: &[Value]) {
    fs::create_dir_all(bin).unwrap();
    let mismatched = json!({"pid": 4243, "sessionId": "s-reused", "cwd": "/home/dev/proj",
        "procStart": "1", "kind": "interactive", "status": "busy"});
    let script_run = json!({"pid": 4244, "sessionId": "s-script", "cwd": "/home/dev/proj",
        "procStart": "777", "kind": "sdk-cli", "status": "busy"});
    let dead = json!({"pid": 4245, "sessionId": "s-dead", "cwd": "/home/dev/proj",
        "status": "busy"});
    let mut lines = vec![
        format!("printf '%s\\n' \"$*\" >> {}", log.display()),
        "printf 'L\\n'".to_string(),
    ];
    for (pid, start, body) in [
        (4242, "777", session_file),
        (4243, "777", &mismatched),
        (4244, "777", &script_run),
        (4245, "-", &dead),
    ] {
        lines.push(format!("printf 'S {pid} {start} %s\\n' '{body}'"));
    }
    lines.push("printf '.\\n'".to_string());
    lines.push(format!(
        "printf 'T {}\\n'",
        session_file["sessionId"].as_str().unwrap()
    ));
    for line in transcript_lines {
        lines.push(format!("printf '%s\\n' '{line}'"));
    }
    lines.push("printf '.\\n'".to_string());
    lines.push("cat > /dev/null".to_string());
    let program = bin.join("ssh");
    fs::write(&program, format!("#!/bin/sh\n{}\n", lines.join("\n"))).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
}

fn remote_row(core: &Core, id: &str) -> Option<Value> {
    let rows = snap(&core.socket(), "claude.sessions");
    rows.as_array()?.iter().find(|row| row["id"] == id).cloned()
}

#[test]
fn sessions_on_a_remote_ssh_host_are_listed_and_jumped_to() {
    let home = scratch("remote");
    let run = home.join("run");
    let config = home.join("claude");
    let bin = home.join("bin");
    let (ssh_log, code_log) = (home.join("ssh.log"), home.join("code.log"));
    fs::create_dir_all(&run).unwrap();
    fake_code(&bin, &code_log);
    let session_file = json!({"pid": 4242, "sessionId": "s-remote", "cwd": "/home/dev/proj",
        "startedAt": 1_700_000_000_000_i64, "procStart": "777", "kind": "interactive",
        "entrypoint": "claude-vscode", "status": "busy",
        "statusUpdatedAt": now_ms() - DONE_AGO_MS});
    let step = json!({"type": "assistant", "message": {"content": [{"type": "tool_use",
        "name": "Bash", "input": {"command": "cargo test", "description": "Run the tests"}}]}});
    fake_ssh(
        &bin,
        &ssh_log,
        &session_file,
        &[json!({"type": "ai-title", "aiTitle": "Remote task"}), step],
    );
    let requests = fake_hyprland(&run, &clients(0));
    let events = fake_event_socket(&run);
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let core = Core::start_with(
        &["--modules", "claude", "--allow", "claude"],
        &[
            ("CLAUDE_CONFIG_DIR", config.to_str().unwrap()),
            ("XDG_RUNTIME_DIR", run.to_str().unwrap()),
            ("HYPRLAND_INSTANCE_SIGNATURE", SIGNATURE),
            ("HOME", "/home/someone"),
            ("PATH", &path),
        ],
    );
    eventually(Duration::from_secs(5), || {
        remote_row(&core, "s-remote").is_some_and(|row| row["title"] == "Remote task")
    });
    let row = remote_row(&core, "s-remote").unwrap();
    assert_eq!(row["status"], "busy");
    assert_eq!(row["vscode"], true);
    assert_eq!(row["project"], "proj");
    let rows = snap(&core.socket(), "claude.sessions");
    assert_eq!(
        rows.as_array().unwrap().len(),
        1,
        "a reused pid, a script and a dead process are not listed"
    );
    one_connection_per_host(&ssh_log);
    jump_goes_to_the_remote_window(&core, &requests, &code_log);

    close_remote_window(&run, &events);
    eventually(Duration::from_secs(5), || {
        remote_row(&core, "s-remote").is_none()
    });
    drop(core);
    drop(events);
    common::remove_dir_if_present(&home);
}

fn one_connection_per_host(ssh_log: &Path) {
    let started = fs::read_to_string(ssh_log).unwrap();
    let started: Vec<&str> = started
        .lines()
        .filter(|line| line.starts_with("-T "))
        .collect();
    assert_eq!(started.len(), 1, "one connection for the one host");
    assert!(
        started[0].starts_with(
            "-T -o BatchMode=yes -o ConnectTimeout=15 -o ServerAliveInterval=30 \
             -o ServerAliveCountMax=3 devbox bash -c "
        ),
        "{}",
        started[0]
    );
}

fn jump_goes_to_the_remote_window(core: &Core, requests: &Requests, code_log: &Path) {
    let mut ui = core.client(Role::Ui);
    let found = call(&mut ui, "claude.jump", json!({"id": "s-remote"})).unwrap();
    assert_eq!(found, json!({"found": true}));
    assert_eq!(
        dispatched(requests),
        ["dispatch hl.dsp.focus({ window = 'address:0xa3' })"],
        "the Remote-SSH window of that host, not the local one on the same folder"
    );
    eventually(Duration::from_secs(2), || code_calls(code_log).len() == 1);
    assert_eq!(
        code_calls(code_log),
        ["--open-url vscode://anthropic.claude-code/open?session=s-remote"]
    );
}

fn close_remote_window(run: &Path, events: &EventStreams) {
    let without_remote: Vec<Value> = clients(0)
        .as_array()
        .unwrap()
        .iter()
        .filter(|window| window["address"] != "0xa3")
        .cloned()
        .collect();
    fs::write(
        run.join("clients.json"),
        Value::from(without_remote).to_string(),
    )
    .unwrap();
    say(events, "closewindow>>a3");
}
