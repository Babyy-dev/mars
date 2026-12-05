#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use common::{Core, SHORT_WAIT, eventually, is_published_snap, next, snap, until};
use mars_core_proto::client::Client;
use mars_core_proto::mirror::Mirror;
use mars_core_proto::{FromCore, ListOp, Msg, Role};
use serde_json::{Value, json};

fn scratch(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("mars-core-fake-{}-{name}", std::process::id()));
    common::remove_dir_if_present(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn theme_follows_the_colours_file() {
    let home = scratch("theme");
    let dir = home.join("mars/theme");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("colors.css"),
        "@define-color bg #2E3440;\n@define-color orange #D08770;\n",
    )
    .unwrap();
    let core = Core::start_with(
        &["--modules", "theme"],
        &[("XDG_CONFIG_HOME", home.to_str().unwrap())],
    );
    let mut c = core.client(Role::Ctl);
    c.sub(&["theme"]).unwrap().unwrap();
    let mut m = Mirror::new();
    m.apply(&until(&mut c, SHORT_WAIT, is_published_snap))
        .unwrap();
    let t = m.get("theme").unwrap().clone();
    assert_eq!(t["colors"]["orange"], "#D08770");
    assert_eq!(t["colors"]["fg"], "#D8DEE9", "the fallback");
    assert_eq!(t["dark"], true);
    std::fs::write(
        dir.join("colors.css.tmp"),
        "@define-color bg #ECEFF4;\n@define-color orange #D08770;\n",
    )
    .unwrap();
    std::fs::rename(dir.join("colors.css.tmp"), dir.join("colors.css")).unwrap();
    let msg = until(&mut c, Duration::from_secs(3), |m| {
        matches!(m, FromCore::Set { .. })
    });
    m.apply(&msg).unwrap();
    let FromCore::Set { data, .. } = &msg else {
        unreachable!()
    };
    assert_eq!(
        data["colors"],
        json!({"bg": "#ECEFF4"}),
        "only what changed travels"
    );
    assert_eq!(m.get("theme").unwrap()["dark"], false);
    common::remove_dir_if_present(&home);
}

struct FakeHypr {
    state: Arc<Mutex<Value>>,
    queries: Arc<AtomicUsize>,
    events: mpsc::Sender<String>,
}

fn fake_hypr(run: &Path, sig: &str) -> FakeHypr {
    let dir = run.join("hypr").join(sig);
    std::fs::create_dir_all(&dir).unwrap();
    let state = Arc::new(Mutex::new(
        json!({"workspaces": [], "monitors": [], "activewindow": {}}),
    ));
    let queries = Arc::new(AtomicUsize::new(0));
    let req = UnixListener::bind(dir.join(".socket.sock")).unwrap();
    let (st, q) = (Arc::clone(&state), Arc::clone(&queries));
    thread::spawn(move || {
        for s in req.incoming().flatten() {
            let mut s = s;
            let mut buf = [0u8; 256];
            let n = s.read(&mut buf).unwrap_or(0);
            let ask = String::from_utf8_lossy(&buf[..n]).to_string();
            let Some(what) = ask.strip_prefix("j/").map(str::to_string) else {
                send_if_connected(&mut s, "ok");
                continue;
            };
            if what == "workspaces" {
                q.fetch_add(1, Ordering::SeqCst);
            }
            let answer = st.lock().unwrap()[what.as_str()].to_string();
            send_if_connected(&mut s, &answer);
        }
    });
    let ev = UnixListener::bind(dir.join(".socket2.sock")).unwrap();
    let (tx, rx) = mpsc::channel::<String>();
    thread::spawn(move || {
        let mut conn: Option<UnixStream> = None;
        ev.set_nonblocking(true).unwrap();
        loop {
            if let Ok((s, _)) = ev.accept() {
                conn = Some(s);
            }
            match rx.recv_timeout(Duration::from_millis(10)) {
                Ok(text) if text == "CLOSE" => conn = None,
                Ok(text) => {
                    if conn.is_none() {
                        conn = ev.accept().ok().map(|(s, _)| s);
                    }
                    if let Some(c) = conn.as_mut() {
                        send_if_connected(c, &text);
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => return,
            }
        }
    });
    FakeHypr {
        state,
        queries,
        events: tx,
    }
}

fn ws(id: i64, windows: i64) -> Value {
    json!({"id": id, "name": id.to_string(), "monitor": "eDP-1", "windows": windows})
}

fn next_list_of(client: &mut Client, topic: &str, secs: u64) -> Msg {
    until(
        client,
        Duration::from_secs(secs),
        |msg| matches!(msg, FromCore::List { topic: changed, .. } if changed == topic),
    )
}

fn list_ops(msg: &Msg) -> &[ListOp] {
    let FromCore::List { ops, .. } = msg else {
        unreachable!("next_list_of gives list changes")
    };
    ops
}

#[test]
fn hypr_workspaces_follow_the_event_stream() {
    let run = scratch("hypr");
    let fake = fake_hypr(&run, "SIG");
    *fake.state.lock().unwrap() = json!({
        "workspaces": [ws(2, 1), ws(1, 0)],
        "monitors": [{"name": "eDP-1", "focused": true, "x": 0, "y": 0, "width": 2880, "height": 1800, "scale": 1.6, "activeWorkspace": {"id": 1}}],
        "activewindow": {},
    });
    let core = Core::start_with(
        &["--modules", "hypr"],
        &[
            ("XDG_RUNTIME_DIR", run.to_str().unwrap()),
            ("HYPRLAND_INSTANCE_SIGNATURE", "SIG"),
        ],
    );
    let mut client = core.client(Role::Ctl);
    eventually(Duration::from_secs(3), || {
        snap(&core.socket(), "hypr.workspaces")
            .as_array()
            .is_some_and(|workspaces| workspaces.len() == 2)
    });
    client
        .sub(&[
            "hypr.workspaces",
            "hypr.monitors",
            "hypr.active",
            "hypr.bar/eDP-1",
        ])
        .unwrap()
        .unwrap();
    let mut mirror = Mirror::new();
    while !mirror.ready("hypr.bar/eDP-1") || mirror.get("hypr.active").is_none() {
        mirror.apply(&next(&mut client, SHORT_WAIT)).unwrap();
    }
    bar_slots_start_as_hyprland_says(&mirror);
    a_new_workspace_is_one_insert_and_one_bar_update(&fake, &mut client, &mut mirror);
    a_burst_of_events_is_one_query(&fake, &mut client, &mut mirror);
    hyprland_coming_back_is_read_again(&fake, &mut client, &mut mirror);
    common::remove_dir_if_present(&run);
}

fn bar_slots_start_as_hyprland_says(mirror: &Mirror) {
    let bar = mirror.get("hypr.bar/eDP-1").unwrap().clone();
    let slots: Vec<(String, bool, bool)> = bar
        .as_array()
        .unwrap()
        .iter()
        .map(|slot| {
            (
                slot["label"].as_str().unwrap().to_string(),
                slot["active"].as_bool().unwrap(),
                slot["empty"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        slots[..2],
        [
            ("\u{f405}".to_string(), true, true),
            ("1".to_string(), false, false)
        ]
    );
    assert_eq!(slots.len(), 5);
    assert_eq!(
        mirror.get("hypr.workspaces").unwrap()[0]["id"],
        "1",
        "in id order"
    );
    assert_eq!(mirror.get("hypr.monitors").unwrap()[0]["active_ws"], 1);
    assert_eq!(mirror.get("hypr.active").unwrap()["window"], Value::Null);
}

fn a_new_workspace_is_one_insert_and_one_bar_update(
    fake: &FakeHypr,
    client: &mut Client,
    mirror: &mut Mirror,
) {
    fake.state.lock().unwrap()["workspaces"] = json!([ws(1, 0), ws(2, 1), ws(3, 1)]);
    fake.events.send("createworkspacev2>>3,3\n".into()).unwrap();
    let msg = next_list_of(client, "hypr.workspaces", 3);
    let ops = list_ops(&msg);
    assert!(matches!(ops, [ListOp::Insert { at: 2, .. }]), "{ops:?}");
    mirror.apply(&msg).unwrap();
    let msg = next_list_of(client, "hypr.bar/eDP-1", 3);
    let ops = list_ops(&msg);
    assert!(matches!(ops, [ListOp::Update { at: 2, .. }]), "{ops:?}");
}

fn a_burst_of_events_is_one_query(fake: &FakeHypr, client: &mut Client, mirror: &mut Mirror) {
    thread::sleep(Duration::from_millis(100));
    let before = fake.queries.load(Ordering::SeqCst);
    fake.state.lock().unwrap()["workspaces"] = json!([ws(1, 2), ws(2, 1), ws(3, 1)]);
    fake.events
        .send(
            "openwindow>>a,1,x,y\nopenwindow>>b,1,x,y\nmovewindowv2>>a,1,1\nactivewindow>>x,y\n"
                .into(),
        )
        .unwrap();
    mirror
        .apply(&next_list_of(client, "hypr.workspaces", 3))
        .unwrap();
    thread::sleep(Duration::from_millis(100));
    assert_eq!(fake.queries.load(Ordering::SeqCst) - before, 1, "coalesced");
    assert_eq!(mirror.get("hypr.workspaces").unwrap()[0]["windows"], 2);
}

fn hyprland_coming_back_is_read_again(fake: &FakeHypr, client: &mut Client, mirror: &mut Mirror) {
    fake.events.send("CLOSE".into()).unwrap();
    thread::sleep(Duration::from_millis(100));
    fake.state.lock().unwrap()["workspaces"] = json!([ws(1, 2)]);
    mirror
        .apply(&next_list_of(client, "hypr.workspaces", 5))
        .unwrap();
    assert_eq!(
        mirror
            .get("hypr.workspaces")
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

fn proc_start(pid: u32) -> String {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    stat.rsplit_once(')')
        .unwrap()
        .1
        .split_whitespace()
        .nth(19)
        .unwrap()
        .to_string()
}

fn now_ms() -> i64 {
    let since_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    i64::try_from(since_epoch.as_millis()).unwrap()
}

struct ClaudeSession {
    sessions: std::path::PathBuf,
    pid: u32,
}

impl ClaudeSession {
    fn write(&self, status: &str, at: i64) {
        let file = json!({"pid": self.pid, "sessionId": "s-1", "cwd": "/home/someone/proj.x",
               "startedAt": 1_700_000_000_000_i64, "procStart": proc_start(self.pid),
               "kind": "interactive", "entrypoint": "cli", "status": status, "statusUpdatedAt": at});
        let tmp = self.sessions.join(".tmp");
        std::fs::write(&tmp, file.to_string()).unwrap();
        std::fs::rename(&tmp, self.sessions.join(format!("{}.json", self.pid))).unwrap();
    }
}

fn unlisted_sessions(sessions: &Path) {
    std::fs::write(
        sessions.join("1.json"),
        json!({"pid": 1, "sessionId": "init", "kind": "sdk"}).to_string(),
    )
    .unwrap();
    let stale =
        json!({"pid": std::process::id(), "sessionId": "old", "procStart": "1", "status": "idle"});
    std::fs::write(
        sessions.join(format!("{}.json", std::process::id())),
        stale.to_string(),
    )
    .unwrap();
}

fn transcript_with_title_and_a_step(config: &Path) {
    let projects = config.join("projects/-home-someone-proj-x");
    std::fs::create_dir_all(&projects).unwrap();
    let lines = [
        json!({"type": "ai-title", "aiTitle": "Fix the flaky test"}),
        json!({"type": "last-prompt", "lastPrompt": "please fix\nthe test"}),
        json!({"type": "user", "message": {"content": "please fix the test"}}),
        json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "Bash", "input": {"command": "cargo test"}}]}}),
    ];
    let text: Vec<String> = lines.iter().map(ToString::to_string).collect();
    std::fs::write(projects.join("s-1.jsonl"), format!("{}\n", text.join("\n"))).unwrap();
}

#[test]
fn claude_sessions_follow_files_and_processes() {
    let home = scratch("claude");
    let config = home.join("claude");
    let sessions = config.join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let mut child = std::process::Command::new("sleep")
        .arg("60")
        .spawn()
        .unwrap();
    let session = ClaudeSession {
        sessions: sessions.clone(),
        pid: child.id(),
    };
    let started_ms = now_ms();
    session.write("busy", started_ms);
    unlisted_sessions(&sessions);
    transcript_with_title_and_a_step(&config);
    let core = Core::start_with(
        &["--modules", "claude"],
        &[
            ("CLAUDE_CONFIG_DIR", config.to_str().unwrap()),
            ("XDG_RUNTIME_DIR", home.to_str().unwrap()),
        ],
    );
    let mut client = core.client(Role::Ctl);
    eventually(Duration::from_secs(3), || {
        snap(&core.socket(), "claude.sessions")
            .as_array()
            .is_some_and(|rows| rows.len() == 1)
    });
    client
        .sub(&["claude.sessions", "claude.summary"])
        .unwrap()
        .unwrap();
    let mut mirror = Mirror::new();
    mirror.apply(&next(&mut client, SHORT_WAIT)).unwrap();
    mirror.apply(&next(&mut client, SHORT_WAIT)).unwrap();
    a_working_session_shows_its_title_step_and_prompt(&mirror);
    session.write("idle", started_ms + 5000);
    finishing_marks_it_unseen_and_asks(&mut client, &mut mirror);
    child.kill().unwrap();
    child.wait().unwrap();
    its_process_ending_removes_it_at_once(&mut client, &mut mirror);
    client
        .call("claude.mark_seen", json!({"ids": ["s-1"]}))
        .unwrap()
        .unwrap();
    common::remove_dir_if_present(&home);
}

fn a_working_session_shows_its_title_step_and_prompt(mirror: &Mirror) {
    let row = mirror.get("claude.sessions").unwrap()[0].clone();
    assert_eq!(row["title"], "Fix the flaky test");
    assert_eq!(row["status"], "busy");
    assert_eq!(row["sub"], "proj.x · Run cargo test · just now");
    assert_eq!(row["prompt"], "You: “please fix the test”");
    assert_eq!(row["icons"], json!(["utilities-terminal"]));
    let summary = mirror.get("claude.summary").unwrap().clone();
    assert_eq!(
        (summary["state"].as_str(), summary["count"].as_i64()),
        (Some("working"), Some(1))
    );
    assert_eq!(
        summary["busy_text"],
        "Claude is still working · the laptop sleeps once it's done"
    );
}

fn finishing_marks_it_unseen_and_asks(client: &mut Client, mirror: &mut Mirror) {
    let started = Instant::now();
    while mirror.get("claude.summary").unwrap()["state"] != "needs" {
        mirror.apply(&next(client, SHORT_WAIT)).unwrap();
    }
    let row = &mirror.get("claude.sessions").unwrap()[0];
    assert_eq!(
        (row["unseen"].as_bool(), row["badge"].as_str()),
        (Some(true), Some("\u{F012C}"))
    );
    assert_eq!(row["sub"], "proj.x · finished just now");
    assert_eq!(mirror.get("claude.summary").unwrap()["asked"], 1);
    assert!(started.elapsed() < Duration::from_secs(1));
}

fn its_process_ending_removes_it_at_once(client: &mut Client, mirror: &mut Mirror) {
    let started = Instant::now();
    while mirror
        .get("claude.sessions")
        .unwrap()
        .as_array()
        .unwrap()
        .len()
        == 1
    {
        mirror.apply(&next(client, SHORT_WAIT)).unwrap();
    }
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "pidfd: {:?}",
        started.elapsed()
    );
    while mirror.get("claude.summary").unwrap()["state"] != "quiet" {
        mirror.apply(&next(client, SHORT_WAIT)).unwrap();
    }
    assert_eq!(
        mirror.get("claude.summary").unwrap()["summary"],
        "Claude Code"
    );
}

fn step(tool: &str, input: &Value) -> String {
    format!(
        "{}\n",
        json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": tool, "input": input}]}})
    )
}

fn sub_starts_with(sub: &impl Fn() -> String, prefix: &str) {
    eventually(Duration::from_secs(3), || sub().starts_with(prefix));
}

#[test]
fn claude_steps_follow_while_the_bar_tooltip_shows() {
    let home = scratch("claude-tooltip");
    let config = home.join("claude");
    let sessions = config.join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let mut child = std::process::Command::new("sleep")
        .arg("60")
        .spawn()
        .unwrap();
    let pid = child.id();
    let now_ms = now_ms();
    let file = json!({"pid": pid, "sessionId": "s-2", "cwd": "/w/p", "startedAt": now_ms - 10_000, "procStart": proc_start(pid),
                      "status": "busy", "statusUpdatedAt": now_ms});
    std::fs::write(sessions.join(format!("{pid}.json")), file.to_string()).unwrap();
    let transcript = config.join("projects/-w-p/s-2.jsonl");
    std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    std::fs::write(
        &transcript,
        step("Read", &json!({"file_path": "/a/first.rs"})),
    )
    .unwrap();
    let core = Core::start_with(
        &["--modules", "claude"],
        &[
            ("CLAUDE_CONFIG_DIR", config.to_str().unwrap()),
            ("XDG_RUNTIME_DIR", home.to_str().unwrap()),
        ],
    );
    let sub = || {
        snap(&core.socket(), "claude.sessions")[0]["sub"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    };
    sub_starts_with(&sub, "Read first.rs");
    let append = |text: String| {
        std::fs::OpenOptions::new()
            .append(true)
            .open(&transcript)
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    };
    append(step("Edit", &json!({"file_path": "/a/second.rs"})));
    thread::sleep(Duration::from_millis(800));
    assert!(sub().starts_with("Read first.rs"), "{}", sub());
    let mut ui = core.client(Role::Ui);
    ui.call("ui.shown", json!({"surfaces": ["bar", "claude.tooltip"]}))
        .unwrap()
        .unwrap();
    sub_starts_with(&sub, "Edit second.rs");
    append(step("Write", &json!({"file_path": "/a/third.rs"})));
    sub_starts_with(&sub, "Write third.rs");
    child.kill().unwrap();
    child.wait().unwrap();
    common::remove_dir_if_present(&home);
}

fn send_if_connected(stream: &mut UnixStream, text: &str) {
    drop(stream.write_all(text.as_bytes()));
}
