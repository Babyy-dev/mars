#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::collections::VecDeque;
use std::env;
use std::ffi::c_long;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use common::fprintd::{self, Reader, Refusal};
use common::{Bus, BusKind, Core, LONG_WAIT, eventually, remove_dir_if_present, until};
use mars_core_proto::Role;
use mars_core_proto::client::Client;
use mars_core_proto::mirror::Mirror;
use mars_core_proto::msg::{FromCore, Msg};
use serde_json::{Value, json};
use tokio::runtime::Runtime;
use tokio::sync::Notify;
use zbus::Connection;

const TOPIC: &str = "fingerprint";
const READER_TOPIC: &str = "fingerprint.reader";
const UNLOCK_TOPIC: &str = "fingerprint.unlock";
const EVENTS: &str = "fingerprint.events";
const HWDB: &str = "usr/lib/udev/hwdb.d/60-autosuspend-fingerprint-reader.hwdb";
const KNOWN_READERS: &str = "# Supported by libfprint driver egismoc\nusb:v1C7Ap05A5*\n \
    ID_AUTOSUSPEND=1\n# Known unsupported devices\nusb:v1C7Ap05A6*\n";
const LID_STATE: &str = "proc/acpi/button/lid/LID0/state";
const HELPER_SOCKET: &str = "run/mars/fingerprint.sock";
const PAM_STACK: &str = "etc/pam.d/polkit-1";
const MARS_STACK: &str = "#%PAM-1.0 written by /etc/mars/fingerprint (Settings > Fingerprint)\n";
const HAND_WRITTEN: &str = "refused: /etc/pam.d/polkit-1 was changed by hand";
const CHANGED_BY_HAND: &str = "The administrator prompts' PAM file was changed by hand";
const NOT_SET_UP: &str = "Fingerprint for administrator prompts isn't set up yet: run setup.sh.";
const LID_SWITCH_CLASS: &str = "sys/class/input/event5/device/capabilities";
const LID_SWITCH_NODE: &str = "dev/input/event5";
const EV_SW: u16 = 0x05;
const SW_LID: u16 = 0x00;
const STOPPED: &str = "Adding the fingerprint was stopped before it began";
const LOCKED_FIRST: &str = "Not removed: the screen locked first";
const QUIET_FOR: Duration = Duration::from_millis(800);

struct Machine {
    root: PathBuf,
    bus: Bus,
    runtime: Runtime,
    reader: Arc<Reader>,
    fprintd: Option<Connection>,
}

impl Machine {
    fn new(case: &str, plugged: bool) -> Machine {
        let root = env::temp_dir().join(format!("mars-core-fingerprint-{case}-{}", process::id()));
        remove_dir_if_present(&root);
        let hwdb = root.join(HWDB);
        fs::create_dir_all(hwdb.parent().unwrap()).unwrap();
        fs::write(&hwdb, KNOWN_READERS).unwrap();
        if plugged {
            plug(&root, "1c7a", "05a5");
        }
        let lid = root.join(LID_STATE);
        fs::create_dir_all(lid.parent().unwrap()).unwrap();
        fs::write(&lid, "state:      open\n").unwrap();
        fs::create_dir_all(root.join("config/mars")).unwrap();
        Machine {
            root,
            bus: Bus::start(BusKind::System),
            runtime: tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .enable_all()
                .build()
                .unwrap(),
            reader: Arc::default(),
            fprintd: None,
        }
    }

    fn with_fprintd(mut self, reader: Arc<Reader>) -> Machine {
        self.reader = reader;
        self.fprintd_comes();
        self
    }

    fn fprintd_comes(&mut self) {
        let served = fprintd::serve(&self.bus.address, Arc::clone(&self.reader));
        self.fprintd = Some(self.runtime.block_on(served));
    }

    fn fprintd_leaves(&mut self) {
        let fprintd = self.fprintd.take().unwrap();
        self.runtime.block_on(fprintd::leave(fprintd));
    }

    fn with_lid_switch(&self) -> File {
        let class = self.root.join(LID_SWITCH_CLASS);
        fs::create_dir_all(&class).unwrap();
        fs::write(class.join("sw"), "1\n").unwrap();
        let node = self.root.join(LID_SWITCH_NODE);
        fs::create_dir_all(node.parent().unwrap()).unwrap();
        let made = Command::new("mkfifo").arg(&node).status().unwrap();
        assert!(made.success());
        OpenOptions::new()
            .read(true)
            .write(true)
            .open(&node)
            .unwrap()
    }

    fn lid(&self, switch: &mut File, shut: bool) {
        let state = if shut { "closed" } else { "open" };
        fs::write(self.root.join(LID_STATE), format!("state:      {state}\n")).unwrap();
        let mut record = vec![0u8; 2 * size_of::<c_long>()];
        record.extend_from_slice(&EV_SW.to_ne_bytes());
        record.extend_from_slice(&SW_LID.to_ne_bytes());
        record.extend_from_slice(&i32::from(shut).to_ne_bytes());
        switch.write_all(&record).unwrap();
    }

    fn core(&self) -> Core {
        let config = self.root.join("config");
        Core::start_with(
            &["--modules", "fingerprint"],
            &[
                ("MARS_SYSROOT", self.root.to_str().unwrap()),
                ("DBUS_SYSTEM_BUS_ADDRESS", &self.bus.address),
                ("XDG_CONFIG_HOME", config.to_str().unwrap()),
            ],
        )
    }

    fn with_helper(&self, answers: &[&'static str]) -> Arc<Mutex<Vec<String>>> {
        fs::create_dir_all(self.root.join("run/mars")).unwrap();
        fs::create_dir_all(self.root.join("etc/pam.d")).unwrap();
        let listener = UnixListener::bind(self.root.join(HELPER_SOCKET)).unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let heard = Arc::clone(&requests);
        let mut answers: VecDeque<&'static str> = answers.iter().copied().collect();
        let stack = self.root.join(PAM_STACK);
        thread::spawn(move || {
            for caller in listener.incoming() {
                let mut caller = caller.unwrap();
                let mut request = String::new();
                BufReader::new(&caller).read_line(&mut request).unwrap();
                let request = request.trim_end().to_string();
                let answer = answers.pop_front().unwrap_or("ok");
                if answer == "ok" {
                    helper_changed(&stack, &request);
                }
                heard.lock().unwrap().push(request);
                writeln!(caller, "{answer}").unwrap();
            }
        });
        requests
    }

    fn settings(&self) -> String {
        fs::read_to_string(self.root.join("config/mars/settings.toml")).unwrap_or_default()
    }

    fn calls(&self) -> Vec<String> {
        self.reader.calls()
    }

    fn called(&self, call: &str) -> usize {
        self.calls()
            .iter()
            .filter(|made| made.as_str() == call)
            .count()
    }
}

fn plug(root: &Path, vendor: &str, product: &str) {
    let device = root.join("sys/bus/usb/devices/3-6");
    fs::create_dir_all(&device).unwrap();
    fs::write(device.join("idVendor"), format!("{vendor}\n")).unwrap();
    fs::write(device.join("idProduct"), format!("{product}\n")).unwrap();
}

fn helper_changed(stack: &Path, request: &str) {
    match request {
        "admin-prompts on" => fs::write(stack, MARS_STACK).unwrap(),
        "admin-prompts off" => {
            fs::remove_file(stack).ok();
        }
        _ => {}
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        remove_dir_if_present(&self.root);
    }
}

struct Follower {
    client: Client,
    mirror: Mirror,
    events: Vec<(String, Value)>,
}

impl Follower {
    fn of(core: &Core, topics: &[&str]) -> Follower {
        let mut client = core.client(Role::Ctl);
        client.sub(topics).unwrap().unwrap();
        Follower {
            client,
            mirror: Mirror::new(),
            events: Vec::new(),
        }
    }

    fn heard(&mut self) {
        let msg = until(&mut self.client, LONG_WAIT, |_| true);
        self.keep(&msg);
    }

    fn heard_until_quiet(&mut self) {
        while let Some(msg) = self.client.recv_timeout(QUIET_FOR).unwrap() {
            self.keep(&msg);
        }
    }

    fn keep(&mut self, msg: &Msg) {
        if let FromCore::Ev { ev, data, .. } = msg {
            self.events
                .push((ev.to_string(), data.clone().into_owned()));
        }
        self.mirror.apply(msg).ok();
    }

    fn heard_event(&self, name: &str) -> bool {
        self.events.iter().any(|(ev, _)| ev == name)
    }

    fn state_when(&mut self, topic: &str, wanted: impl Fn(&Value) -> bool) -> Value {
        loop {
            if let Some(state) = self.mirror.get(topic)
                && wanted(state)
            {
                return state.clone();
            }
            self.heard();
        }
    }

    fn event(&mut self, name: &str) -> Value {
        loop {
            if let Some(at) = self.events.iter().position(|(ev, _)| ev == name) {
                return self.events.remove(at).1;
            }
            self.heard();
        }
    }
}

fn phase_is(phase: &'static str) -> impl Fn(&Value) -> bool {
    move |state| state["enrol"]["phase"] == phase
}

fn is_ready(state: &Value) -> bool {
    state["read"] == true && state["reader"] == "ready"
}

fn no_enrol(state: &Value) -> bool {
    state["read"] == true && state["enrol"].is_null()
}

fn asked(core: &Core, verb: &str, args: Value) -> Result<Value, (String, String)> {
    core.client(Role::Ctl)
        .call(verb, args)
        .unwrap()
        .map_err(|error| (error.code, error.msg))
}

#[test]
fn no_reader_lists_none_and_never_calls_fprintd() {
    let machine = Machine::new("none", false).with_fprintd(Reader::with_prints(&["left-thumb"]));
    plug(&machine.root, "046d", "c52b");
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC, READER_TOPIC]);
    let state = page.state_when(TOPIC, |state| state["read"] == true);
    assert_eq!(state["reader"], "none");
    assert_eq!(state["prints"], json!([]));
    assert_eq!(
        page.state_when(READER_TOPIC, |_| true),
        json!({"reader": "none", "listed": false})
    );
    assert!(machine.calls().is_empty(), "{:?}", machine.calls());
}

#[test]
fn a_listed_reader_shows_its_prints_in_slot_order_with_default_names() {
    let machine = Machine::new("list", true)
        .with_fprintd(Reader::with_prints(&["right-thumb", "left-index-finger"]));
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC, READER_TOPIC]);
    assert_eq!(
        page.state_when(READER_TOPIC, |state| state["listed"] == true),
        json!({"reader": "supported", "usb": "1c7a:05a5", "listed": true})
    );
    let state = page.state_when(TOPIC, is_ready);
    assert_eq!(state["scan"], "press");
    assert_eq!(state["touches"], 3);
    assert_eq!(
        state["prints"],
        json!([
            {"slot": "left-index-finger", "name": "Fingerprint 1", "named": false},
            {"slot": "right-thumb", "name": "Fingerprint 2", "named": false},
        ])
    );
    assert_eq!(state["unlock"], true);
    assert_eq!(state["admin_prompts"], false);
    assert!(state["admin_prompts_unavailable"].is_string());
}

#[test]
fn no_fprintd_on_the_bus_is_not_installed() {
    let machine = Machine::new("missing", true);
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    page.state_when(TOPIC, |state| state["reader"] == "not-installed");
    let refused = asked(&core, "fingerprint.enrol", json!({})).unwrap_err();
    assert_eq!(refused.0, "unavailable");
}

fn released_after_stopping(machine: &Machine) {
    eventually(LONG_WAIT, || {
        let calls = machine.calls();
        let stopped = calls.iter().position(|call| call == "EnrollStop");
        let released = calls.iter().rposition(|call| call == "Release");
        stopped
            .zip(released)
            .is_some_and(|(stop, release)| stop < release)
    });
}

#[test]
fn adding_a_fingerprint_counts_touches_then_names_it() {
    let reader = Reader::with_prints(&["right-thumb"]);
    *reader.enrol_statuses.lock().unwrap() = [
        ("enroll-stage-passed", false),
        ("enroll-too-fast", false),
        ("enroll-stage-passed", false),
        ("enroll-completed", true),
    ]
    .into();
    let machine = Machine::new("enrol", true).with_fprintd(reader);
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC, EVENTS]);
    page.state_when(TOPIC, is_ready);

    assert_eq!(
        asked(&core, "fingerprint.enrol", json!({})).unwrap(),
        json!({})
    );
    assert_eq!(
        page.event("fingerprint.touched"),
        json!({"good": true, "hint": null})
    );
    assert_eq!(
        page.event("fingerprint.touched"),
        json!({"good": false, "hint": "Too quick. Rest your finger a moment longer"})
    );
    let naming = page.state_when(TOPIC, phase_is("naming"));
    assert_eq!(naming["enrol"]["slot"], "left-thumb");
    assert_eq!(naming["enrol"]["default_name"], "Fingerprint 1");
    assert_eq!(naming["enrol"]["done"], 3);
    released_after_stopping(&machine);
    assert!(
        machine
            .calls()
            .contains(&"EnrollStart left-thumb".to_string())
    );
    assert_eq!(machine.called("EnrollStop"), 1);

    let taken = asked(
        &core,
        "fingerprint.name",
        json!({"slot": "left-thumb", "name": "fingerprint 2"}),
    )
    .unwrap_err();
    assert_eq!(taken.0, "exists");
    asked(
        &core,
        "fingerprint.name",
        json!({"slot": "left-thumb", "name": "  Desk  "}),
    )
    .unwrap();
    let named = page.state_when(TOPIC, no_enrol);
    assert_eq!(
        named["prints"][0],
        json!({"slot": "left-thumb", "name": "Desk", "named": true})
    );
    assert!(machine.settings().contains("[fingerprint.names]"));
    assert!(machine.settings().contains("left-thumb = \"Desk\""));
}

#[test]
fn each_done_status_fails_with_its_kind() {
    let reader = Reader::with_prints(&[]);
    let machine = Machine::new("failures", true).with_fprintd(Arc::clone(&reader));
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    page.state_when(TOPIC, is_ready);
    for (status, kind, retry) in [
        ("enroll-duplicate", "duplicate", true),
        ("enroll-data-full", "full", false),
        ("enroll-disconnected", "disconnected", true),
        ("enroll-failed", "failed", true),
        ("enroll-unknown-error", "error", true),
    ] {
        *reader.enrol_statuses.lock().unwrap() = [(status, true)].into();
        asked(&core, "fingerprint.enrol", json!({})).unwrap();
        let failed = page.state_when(TOPIC, |state| {
            state["enrol"]["phase"] == "failed" && state["enrol"]["failure"]["kind"] == kind
        });
        assert_eq!(failed["enrol"]["failure"]["retry"], retry, "{status}");
    }
    asked(&core, "fingerprint.enrol_stop", json!({})).unwrap();
    page.state_when(TOPIC, no_enrol);
}

#[test]
fn stopping_or_unfollowing_releases_the_reader() {
    let machine = Machine::new("stop", true).with_fprintd(Reader::with_prints(&[]));
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    page.state_when(TOPIC, is_ready);
    asked(&core, "fingerprint.enrol", json!({})).unwrap();
    page.state_when(TOPIC, phase_is("scanning"));
    let again = asked(&core, "fingerprint.enrol", json!({})).unwrap_err();
    assert_eq!(
        again,
        ("busy".into(), "A fingerprint is being added already".into())
    );
    asked(&core, "fingerprint.enrol_stop", json!({})).unwrap();
    eventually(LONG_WAIT, || machine.called("Release") == 1);
    assert_eq!(machine.called("EnrollStop"), 1);

    asked(&core, "fingerprint.enrol", json!({})).unwrap();
    page.state_when(TOPIC, phase_is("scanning"));
    drop(page);
    eventually(LONG_WAIT, || machine.called("Release") == 2);
    assert_eq!(machine.called("EnrollStop"), 2);
}

#[test]
fn the_lock_ends_an_enrolment_and_refuses_new_ones() {
    let machine = Machine::new("locked", true).with_fprintd(Reader::with_prints(&[]));
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    page.state_when(TOPIC, is_ready);
    asked(&core, "fingerprint.enrol", json!({})).unwrap();
    page.state_when(TOPIC, phase_is("scanning"));
    let mut locker = core.client(Role::Ui);
    locker
        .call("ui.shown", json!({"surfaces": ["lock"]}))
        .unwrap()
        .unwrap();
    page.state_when(TOPIC, no_enrol);
    eventually(LONG_WAIT, || machine.called("Release") == 1);
    let refused = asked(&core, "fingerprint.enrol", json!({})).unwrap_err();
    assert_eq!(refused, ("busy".into(), "The screen is locked".into()));
}

#[test]
fn removing_asks_fprintd_and_drops_the_name() {
    let machine = Machine::new("remove", true)
        .with_fprintd(Reader::with_prints(&["left-thumb", "right-thumb"]));
    fs::write(
        machine.root.join("config/mars/settings.toml"),
        "[fingerprint.names]\nleft-thumb = \"Desk\"\nright-thumb = \"Home\"\n",
    )
    .unwrap();
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    page.state_when(TOPIC, is_ready);
    let missing = asked(
        &core,
        "fingerprint.remove",
        json!({"slot": "left-ring-finger"}),
    );
    assert_eq!(missing.unwrap_err().0, "not_found");

    asked(&core, "fingerprint.remove", json!({"slot": "left-thumb"})).unwrap();
    let state = page.state_when(TOPIC, |state| {
        state["prints"].as_array().unwrap().len() == 1
    });
    assert_eq!(state["prints"][0]["name"], "Home");
    assert!(!machine.settings().contains("Desk"));
    assert!(
        machine
            .calls()
            .contains(&"DeleteEnrolledFinger left-thumb".to_string())
    );

    asked(&core, "fingerprint.remove_all", json!({})).unwrap();
    page.state_when(TOPIC, |state| state["prints"] == json!([]));
    assert_eq!(machine.called("DeleteEnrolledFingers2"), 1);
    assert!(!machine.settings().contains("Home"));
    eventually(LONG_WAIT, || machine.called("Release") == 2);
}

#[test]
fn a_dismissed_password_ask_ends_quietly_or_refuses_the_removal() {
    let reader = Reader::with_prints(&["left-thumb"]);
    *reader.ask_refusal.lock().unwrap() = Some(Refusal::Dismissed);
    let machine = Machine::new("dismissed", true).with_fprintd(reader);
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    page.state_when(TOPIC, is_ready);
    asked(&core, "fingerprint.enrol", json!({})).unwrap();
    eventually(LONG_WAIT, || machine.called("Release") == 1);
    let state = page.state_when(TOPIC, no_enrol);
    assert!(state["enrol"].is_null());

    let refused = asked(&core, "fingerprint.remove", json!({"slot": "left-thumb"})).unwrap_err();
    assert_eq!(
        refused,
        (
            "denied".into(),
            "Not removed: the password wasn't given".into()
        )
    );
}

#[test]
fn a_reader_held_elsewhere_is_busy() {
    let reader = Reader::with_prints(&[]);
    *reader.claim_refusal.lock().unwrap() = Some(Refusal::InUse);
    let machine = Machine::new("in-use", true).with_fprintd(reader);
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    page.state_when(TOPIC, is_ready);
    let refused = asked(&core, "fingerprint.enrol", json!({})).unwrap_err();
    assert_eq!(
        refused,
        (
            "busy".into(),
            "The reader is in use. Try again in a moment.".into()
        )
    );
    page.state_when(TOPIC, no_enrol);
}

fn show_unlock_prompt(core: &Core) -> Client {
    let mut locker = core.client(Role::Ui);
    locker
        .call("ui.shown", json!({"surfaces": ["lock", "unlock"]}))
        .unwrap()
        .unwrap();
    locker
}

#[test]
fn the_unlock_prompt_keeps_going_past_a_miss_and_a_driver_error_until_a_match() {
    let reader = Reader::with_prints(&["right-thumb"]);
    *reader.verify_outcomes.lock().unwrap() =
        ["verify-no-match", "verify-unknown-error", "verify-match"].into();
    let machine = Machine::new("unlock", true).with_fprintd(reader);
    let core = machine.core();
    let mut lock = Follower::of(&core, &[UNLOCK_TOPIC, EVENTS]);
    assert_eq!(lock.state_when(UNLOCK_TOPIC, |_| true)["state"], "off");
    let _locker = show_unlock_prompt(&core);
    lock.state_when(UNLOCK_TOPIC, |state| state["state"] == "waiting");
    assert_eq!(
        lock.event("fingerprint.missed"),
        json!({"message": "Fingerprint did not match"})
    );
    assert_eq!(lock.event("fingerprint.matched"), json!({}));
    assert!(lock.events.iter().all(|(ev, _)| ev != "fingerprint.missed"));
    eventually(LONG_WAIT, || {
        machine.calls().last().map(String::as_str) == Some("Release")
    });
    let calls = machine.calls();
    let claimed = calls.iter().position(|call| call == "Claim ");
    let verified = calls.iter().position(|call| call == "VerifyStart any");
    assert!(
        claimed
            .zip(verified)
            .is_some_and(|(claim, verify)| claim < verify),
        "{calls:?}"
    );
    assert_eq!(machine.called("VerifyStart any"), 3);
}

#[test]
fn ten_misses_rest_the_reader() {
    let reader = Reader::with_prints(&["right-thumb"]);
    *reader.verify_outcomes.lock().unwrap() = ["verify-no-match"; 10].into();
    let machine = Machine::new("rested", true).with_fprintd(reader);
    let core = machine.core();
    let mut lock = Follower::of(&core, &[UNLOCK_TOPIC, EVENTS]);
    let _locker = show_unlock_prompt(&core);
    let state = lock.state_when(UNLOCK_TOPIC, |state| state["state"] == "rested");
    assert_eq!(state["reading"], false);
    let missed: Vec<Value> = lock
        .events
        .iter()
        .filter(|(ev, _)| ev == "fingerprint.missed")
        .map(|(_, data)| data["message"].clone())
        .collect();
    assert_eq!(missed.len(), 10);
    assert_eq!(
        missed[9],
        "Fingerprint auth disabled (too many failed attempts)"
    );
}

#[test]
fn unlock_switched_off_never_calls_fprintd() {
    let machine =
        Machine::new("switched-off", true).with_fprintd(Reader::with_prints(&["right-thumb"]));
    fs::write(
        machine.root.join("config/mars/settings.toml"),
        "[fingerprint]\nunlock = false\n",
    )
    .unwrap();
    let core = machine.core();
    let mut lock = Follower::of(&core, &[UNLOCK_TOPIC]);
    let _locker = show_unlock_prompt(&core);
    lock.state_when(UNLOCK_TOPIC, |state| state["state"] == "switched-off");
    assert!(machine.calls().is_empty(), "{:?}", machine.calls());
}

#[test]
fn a_shut_lid_shows_no_reader_and_never_calls_fprintd() {
    let machine = Machine::new("lid", true).with_fprintd(Reader::with_prints(&["right-thumb"]));
    fs::write(machine.root.join(LID_STATE), "state:      closed\n").unwrap();
    let core = machine.core();
    let mut lock = Follower::of(&core, &[UNLOCK_TOPIC]);
    let _locker = show_unlock_prompt(&core);
    lock.state_when(UNLOCK_TOPIC, |state| state["state"] == "none");
    assert!(machine.calls().is_empty(), "{:?}", machine.calls());
    let refused = asked(&core, "fingerprint.enrol", json!({})).unwrap_err();
    assert_eq!(refused.0, "busy");
}

#[test]
fn the_unlock_switch_is_stored_in_settings() {
    let machine =
        Machine::new("set-unlock", true).with_fprintd(Reader::with_prints(&["right-thumb"]));
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    assert_eq!(page.state_when(TOPIC, is_ready)["unlock"], true);
    assert_eq!(
        asked(&core, "fingerprint.set", json!({"unlock": false})),
        Ok(json!({}))
    );
    page.state_when(TOPIC, |state| state["unlock"] == false);
    assert!(
        machine.settings().contains("unlock = false"),
        "{}",
        machine.settings()
    );
    assert_eq!(
        asked(&core, "fingerprint.set", json!({})).unwrap_err().0,
        "bad_request"
    );
    assert!(
        machine
            .calls()
            .iter()
            .all(|call| !call.starts_with("Enroll"))
    );
}

#[test]
fn the_admin_prompts_switch_goes_through_the_helper() {
    let machine =
        Machine::new("set-admin", true).with_fprintd(Reader::with_prints(&["right-thumb"]));
    let requests = machine.with_helper(&["ok", "denied", "ok"]);
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    let state = page.state_when(TOPIC, is_ready);
    assert_eq!(state["admin_prompts"], false);
    assert!(state["admin_prompts_unavailable"].is_null());
    assert_eq!(
        asked(&core, "fingerprint.set", json!({"admin_prompts": true})),
        Ok(json!({}))
    );
    page.state_when(TOPIC, |state| state["admin_prompts"] == true);
    assert_eq!(
        asked(&core, "fingerprint.set", json!({"admin_prompts": false})),
        Err((
            "denied".into(),
            "Not changed: the password wasn't given".into()
        ))
    );
    assert_eq!(page.state_when(TOPIC, |_| true)["admin_prompts"], true);
    assert_eq!(
        asked(&core, "fingerprint.set", json!({"admin_prompts": false})),
        Ok(json!({}))
    );
    page.state_when(TOPIC, |state| state["admin_prompts"] == false);
    assert_eq!(
        *requests.lock().unwrap(),
        ["admin-prompts on", "admin-prompts off", "admin-prompts off"]
    );
}

#[test]
fn a_hand_written_stack_makes_the_admin_prompts_switch_unavailable() {
    let machine =
        Machine::new("set-by-hand", true).with_fprintd(Reader::with_prints(&["right-thumb"]));
    machine.with_helper(&[HAND_WRITTEN]);
    fs::write(
        machine.root.join(PAM_STACK),
        "#%PAM-1.0\nauth include system-auth\n",
    )
    .unwrap();
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    let state = page.state_when(TOPIC, is_ready);
    assert_eq!(state["admin_prompts"], false);
    assert_eq!(state["admin_prompts_unavailable"], CHANGED_BY_HAND);
    assert_eq!(
        asked(&core, "fingerprint.set", json!({"admin_prompts": true})),
        Err(("failed".into(), CHANGED_BY_HAND.into()))
    );
}

#[test]
fn no_helper_socket_leaves_the_admin_prompts_switch_unavailable() {
    let machine =
        Machine::new("set-no-helper", true).with_fprintd(Reader::with_prints(&["right-thumb"]));
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    assert_eq!(
        page.state_when(TOPIC, is_ready)["admin_prompts_unavailable"],
        NOT_SET_UP
    );
    assert_eq!(
        asked(&core, "fingerprint.set", json!({"admin_prompts": true})),
        Err(("unavailable".into(), NOT_SET_UP.into()))
    );
}

fn unlock_is(wanted: &'static str) -> impl Fn(&Value) -> bool {
    move |state| state["state"] == wanted
}

fn reshow_unlock_prompt(locker: &mut Client) {
    locker
        .call("ui.shown", json!({"surfaces": ["lock", "unlock"]}))
        .unwrap()
        .unwrap();
}

fn hide_unlock_prompt(locker: &mut Client) {
    locker
        .call("ui.shown", json!({"surfaces": ["lock"]}))
        .unwrap()
        .unwrap();
}

#[test]
fn an_enrol_shows_starting_at_once_and_a_stop_then_cancels_it() {
    let reader = Reader::with_prints(&[]);
    let claims = Arc::new(Notify::new());
    *reader.held_claims.lock().unwrap() = Some(Arc::clone(&claims));
    let machine = Machine::new("starting", true).with_fprintd(Arc::clone(&reader));
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    page.state_when(TOPIC, is_ready);
    let mut enroller = core.client(Role::Ctl);
    let enrolling = thread::spawn(move || {
        enroller
            .call("fingerprint.enrol", json!({}))
            .unwrap()
            .map_err(|error| (error.code, error.msg))
    });
    let starting = page.state_when(TOPIC, phase_is("starting"));
    assert_eq!(
        starting["enrol"],
        json!({"phase": "starting", "done": 0, "reading": false})
    );
    assert_eq!(
        asked(&core, "fingerprint.enrol", json!({})).unwrap_err(),
        ("busy".into(), "A fingerprint is being added already".into())
    );
    eventually(LONG_WAIT, || {
        machine.calls().iter().any(|call| call.starts_with("Claim"))
    });
    asked(&core, "fingerprint.enrol_stop", json!({})).unwrap();
    assert_eq!(
        enrolling.join().unwrap(),
        Err(("canceled".into(), STOPPED.into()))
    );
    *reader.held_claims.lock().unwrap() = None;
    claims.notify_one();
    eventually(LONG_WAIT, || machine.called("Dropped") == 1);
    assert!(!reader.claimed());
    assert_eq!(machine.called("EnrollStart left-thumb"), 0);
}

#[test]
fn unknown_touches_are_null_not_zero() {
    let reader = Reader::with_prints(&[]);
    *reader.stages.lock().unwrap() = 0;
    let machine = Machine::new("touches", true).with_fprintd(reader);
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    assert_eq!(page.state_when(TOPIC, is_ready)["touches"], Value::Null);
    asked(&core, "fingerprint.enrol", json!({})).unwrap();
    let scanning = page.state_when(TOPIC, phase_is("scanning"));
    assert_eq!(scanning["enrol"]["touches"], Value::Null);
}

#[test]
fn fprintd_leaving_mid_enrol_interrupts_it_and_a_new_one_works_once_it_is_back() {
    let mut machine = Machine::new("enrol-gone", true).with_fprintd(Reader::with_prints(&[]));
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    page.state_when(TOPIC, is_ready);
    asked(&core, "fingerprint.enrol", json!({})).unwrap();
    page.state_when(TOPIC, phase_is("scanning"));
    machine.fprintd_leaves();
    let failed = page.state_when(TOPIC, phase_is("failed"));
    assert_eq!(failed["enrol"]["failure"]["kind"], "interrupted");
    machine.fprintd_comes();
    asked(&core, "fingerprint.enrol", json!({})).unwrap();
    page.state_when(TOPIC, phase_is("scanning"));
    assert!(machine.reader.claimed());
}

#[test]
fn fprintd_leaving_mid_verify_shows_none_until_it_comes_back() {
    let mut machine =
        Machine::new("verify-gone", true).with_fprintd(Reader::with_prints(&["right-thumb"]));
    let core = machine.core();
    let mut lock = Follower::of(&core, &[UNLOCK_TOPIC]);
    let _locker = show_unlock_prompt(&core);
    lock.state_when(UNLOCK_TOPIC, unlock_is("waiting"));
    eventually(LONG_WAIT, || machine.reader.claimed());
    machine.fprintd_leaves();
    lock.state_when(UNLOCK_TOPIC, unlock_is("none"));
    machine.fprintd_comes();
    lock.state_when(UNLOCK_TOPIC, unlock_is("waiting"));
    eventually(LONG_WAIT, || machine.called("VerifyStart any") == 2);
    assert!(machine.reader.claimed());
}

#[test]
fn a_reader_whose_service_comes_after_a_none_reading_is_used() {
    let mut machine = Machine::new("late-fprintd", true);
    machine.reader = Reader::with_prints(&["right-thumb"]);
    let core = machine.core();
    let mut lock = Follower::of(&core, &[UNLOCK_TOPIC]);
    let _locker = show_unlock_prompt(&core);
    lock.state_when(UNLOCK_TOPIC, unlock_is("none"));
    machine.fprintd_comes();
    lock.state_when(UNLOCK_TOPIC, unlock_is("waiting"));
    eventually(LONG_WAIT, || machine.reader.claimed());
}

#[test]
fn hiding_the_prompt_mid_verify_gives_the_reader_back() {
    let machine =
        Machine::new("verify-hidden", true).with_fprintd(Reader::with_prints(&["right-thumb"]));
    let core = machine.core();
    let mut lock = Follower::of(&core, &[UNLOCK_TOPIC]);
    let mut locker = show_unlock_prompt(&core);
    lock.state_when(UNLOCK_TOPIC, unlock_is("waiting"));
    eventually(LONG_WAIT, || machine.reader.claimed());
    hide_unlock_prompt(&mut locker);
    lock.state_when(UNLOCK_TOPIC, unlock_is("off"));
    eventually(LONG_WAIT, || !machine.reader.claimed());
    assert_eq!(machine.called("Dropped"), 1, "{:?}", machine.calls());
    assert_eq!(machine.called("VerifyStop"), 0, "{:?}", machine.calls());
    assert_eq!(machine.called("Release"), 0, "{:?}", machine.calls());
}

#[test]
fn the_lid_shutting_mid_lock_stops_the_verify_and_opening_it_starts_again() {
    let machine =
        Machine::new("lid-mid-lock", true).with_fprintd(Reader::with_prints(&["right-thumb"]));
    let mut switch = machine.with_lid_switch();
    let core = machine.core();
    let mut lock = Follower::of(&core, &[UNLOCK_TOPIC]);
    let _locker = show_unlock_prompt(&core);
    lock.state_when(UNLOCK_TOPIC, unlock_is("waiting"));
    eventually(LONG_WAIT, || machine.reader.claimed());
    machine.lid(&mut switch, true);
    lock.state_when(UNLOCK_TOPIC, unlock_is("none"));
    eventually(LONG_WAIT, || !machine.reader.claimed());
    machine.lid(&mut switch, false);
    lock.state_when(UNLOCK_TOPIC, unlock_is("waiting"));
    eventually(LONG_WAIT, || machine.reader.claimed());
    assert_eq!(machine.called("VerifyStart any"), 2);
}

#[test]
fn a_rename_during_a_removal_is_kept() {
    let reader = Reader::with_prints(&["left-thumb", "right-thumb"]);
    let asks = Arc::new(Notify::new());
    *reader.held_asks.lock().unwrap() = Some(Arc::clone(&asks));
    let machine = Machine::new("rename-removing", true).with_fprintd(reader);
    fs::write(
        machine.root.join("config/mars/settings.toml"),
        "[fingerprint.names]\nleft-thumb = \"Desk\"\nright-thumb = \"Home\"\n",
    )
    .unwrap();
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    page.state_when(TOPIC, is_ready);
    let mut remover = core.client(Role::Ctl);
    let removing = thread::spawn(move || {
        remover
            .call("fingerprint.remove", json!({"slot": "left-thumb"}))
            .unwrap()
            .map_err(|error| (error.code, error.msg))
    });
    page.state_when(TOPIC, |state| state["removing"] == json!(["left-thumb"]));
    asked(
        &core,
        "fingerprint.name",
        json!({"slot": "right-thumb", "name": "Office"}),
    )
    .unwrap();
    asks.notify_one();
    assert_eq!(removing.join().unwrap(), Ok(json!({})));
    let state = page.state_when(TOPIC, |state| {
        state["prints"].as_array().unwrap().len() == 1
    });
    assert_eq!(state["prints"][0]["name"], "Office");
    let settings = machine.settings();
    assert!(settings.contains("right-thumb = \"Office\""), "{settings}");
    assert!(!settings.contains("Desk"), "{settings}");
}

#[test]
fn a_new_prints_default_name_skips_a_name_another_print_is_called() {
    let reader = Reader::with_prints(&["left-thumb"]);
    *reader.enrol_statuses.lock().unwrap() =
        [("enroll-stage-passed", false), ("enroll-completed", true)].into();
    let machine = Machine::new("default-taken", true).with_fprintd(reader);
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    page.state_when(TOPIC, is_ready);
    asked(
        &core,
        "fingerprint.name",
        json!({"slot": "left-thumb", "name": "Fingerprint 1"}),
    )
    .unwrap();
    page.state_when(TOPIC, |state| state["prints"][0]["named"] == true);

    asked(&core, "fingerprint.enrol", json!({})).unwrap();
    let naming = page.state_when(TOPIC, phase_is("naming"));
    assert_eq!(naming["enrol"]["slot"], "left-index-finger");
    assert_eq!(naming["enrol"]["default_name"], "Fingerprint 2");
    asked(&core, "fingerprint.enrol_stop", json!({})).unwrap();
    let state = page.state_when(TOPIC, |state| {
        no_enrol(state) && state["prints"].as_array().unwrap().len() == 2
    });
    assert_eq!(
        state["prints"][1],
        json!({"slot": "left-index-finger", "name": "Fingerprint 2", "named": false})
    );
}

#[test]
fn a_new_prints_default_name_takes_the_smallest_free_number() {
    let reader = Reader::with_prints(&["left-thumb", "left-index-finger", "left-middle-finger"]);
    *reader.enrol_statuses.lock().unwrap() =
        [("enroll-stage-passed", false), ("enroll-completed", true)].into();
    let machine = Machine::new("default-gap", true).with_fprintd(reader);
    fs::write(
        machine.root.join("config/mars/settings.toml"),
        "[fingerprint.names]\nleft-thumb = \"Fingerprint 1\"\n\
         left-index-finger = \"Fingerprint 2\"\nleft-middle-finger = \"Office\"\n",
    )
    .unwrap();
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    page.state_when(TOPIC, is_ready);

    asked(&core, "fingerprint.enrol", json!({})).unwrap();
    let naming = page.state_when(TOPIC, phase_is("naming"));
    assert_eq!(naming["enrol"]["slot"], "left-ring-finger");
    assert_eq!(naming["enrol"]["default_name"], "Fingerprint 3");
}

#[test]
fn a_name_another_print_shows_by_default_is_taken() {
    let machine = Machine::new("default-shown", true)
        .with_fprintd(Reader::with_prints(&["left-thumb", "left-index-finger"]));
    fs::write(
        machine.root.join("config/mars/settings.toml"),
        "[fingerprint.names]\nleft-index-finger = \"Fingerprint 1\"\n",
    )
    .unwrap();
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    let state = page.state_when(TOPIC, is_ready);
    assert_eq!(state["prints"][0]["name"], "Fingerprint 2");
    for (slot, name) in [
        ("left-thumb", "fingerprint 1"),
        ("left-index-finger", "FINGERPRINT 2"),
    ] {
        assert_eq!(
            asked(
                &core,
                "fingerprint.name",
                json!({"slot": slot, "name": name})
            ),
            Err(("exists".into(), "Another fingerprint is called that".into()))
        );
    }
    asked(
        &core,
        "fingerprint.name",
        json!({"slot": "left-index-finger", "name": "Desk"}),
    )
    .unwrap();
    let renamed = page.state_when(TOPIC, |state| state["prints"][1]["name"] == "Desk");
    assert_eq!(renamed["prints"][0]["name"], "Fingerprint 1");
}

#[test]
fn the_admin_prompts_switch_turns_off_with_no_reader_connected() {
    let machine = Machine::new("admin-off-unplugged", false);
    let requests = machine.with_helper(&["ok"]);
    fs::write(machine.root.join(PAM_STACK), MARS_STACK).unwrap();
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    let state = page.state_when(TOPIC, |state| state["read"] == true);
    assert_eq!(state["reader"], "none");
    assert_eq!(state["admin_prompts"], true);
    assert_eq!(
        asked(&core, "fingerprint.set", json!({"admin_prompts": false})),
        Ok(json!({}))
    );
    page.state_when(TOPIC, |state| state["admin_prompts"] == false);
    assert_eq!(*requests.lock().unwrap(), ["admin-prompts off"]);
}

#[test]
fn a_match_sent_before_our_verify_began_is_not_ours() {
    let reader = Reader::with_prints(&["right-thumb"]);
    *reader.stray_match.lock().unwrap() = true;
    *reader.verify_outcomes.lock().unwrap() = ["verify-no-match"].into();
    let machine = Machine::new("stray-match", true).with_fprintd(reader);
    let core = machine.core();
    let mut lock = Follower::of(&core, &[UNLOCK_TOPIC, EVENTS]);
    let _locker = show_unlock_prompt(&core);
    assert_eq!(
        lock.event("fingerprint.missed"),
        json!({"message": "Fingerprint did not match"})
    );
    eventually(LONG_WAIT, || machine.called("VerifyStart any") == 2);
    lock.heard_until_quiet();
    assert!(
        !lock.heard_event("fingerprint.matched"),
        "{:?}",
        lock.events
    );
    assert_eq!(lock.state_when(UNLOCK_TOPIC, |_| true)["state"], "waiting");
}

#[test]
fn misses_count_across_the_prompt_hiding_and_showing_until_the_lock_ends() {
    let reader = Reader::with_prints(&["right-thumb"]);
    *reader.verify_outcomes.lock().unwrap() = ["verify-no-match"; 9].into();
    let machine = Machine::new("misses-kept", true).with_fprintd(Arc::clone(&reader));
    let core = machine.core();
    let mut lock = Follower::of(&core, &[UNLOCK_TOPIC, EVENTS]);
    let mut locker = show_unlock_prompt(&core);
    for _ in 0..9 {
        lock.event("fingerprint.missed");
    }
    eventually(LONG_WAIT, || machine.called("VerifyStart any") == 10);
    hide_unlock_prompt(&mut locker);
    lock.state_when(UNLOCK_TOPIC, unlock_is("off"));
    eventually(LONG_WAIT, || !reader.claimed());
    *reader.verify_outcomes.lock().unwrap() = ["verify-no-match"].into();
    reshow_unlock_prompt(&mut locker);
    assert_eq!(
        lock.event("fingerprint.missed"),
        json!({"message": "Fingerprint auth disabled (too many failed attempts)"})
    );
    lock.state_when(UNLOCK_TOPIC, unlock_is("rested"));
    eventually(LONG_WAIT, || !reader.claimed());
}

#[test]
fn a_match_holds_while_the_prompt_shows_and_showing_it_again_verifies_again() {
    let reader = Reader::with_prints(&["right-thumb"]);
    *reader.verify_outcomes.lock().unwrap() = ["verify-match", "verify-match"].into();
    let machine = Machine::new("matched-latch", true).with_fprintd(reader);
    let core = machine.core();
    let mut lock = Follower::of(&core, &[UNLOCK_TOPIC, EVENTS]);
    let mut locker = show_unlock_prompt(&core);
    lock.event("fingerprint.matched");
    eventually(LONG_WAIT, || machine.called("Release") == 1);
    asked(&core, "fingerprint.set", json!({"unlock": true})).unwrap();
    lock.heard_until_quiet();
    assert_eq!(machine.called("Claim "), 1, "{:?}", machine.calls());
    assert_eq!(machine.called("VerifyStart any"), 1);
    hide_unlock_prompt(&mut locker);
    reshow_unlock_prompt(&mut locker);
    lock.event("fingerprint.matched");
    assert_eq!(machine.called("VerifyStart any"), 2);
}

#[test]
fn switching_unlock_off_during_a_lock_stops_the_verify() {
    let machine =
        Machine::new("switch-mid-lock", true).with_fprintd(Reader::with_prints(&["right-thumb"]));
    let core = machine.core();
    let mut lock = Follower::of(&core, &[UNLOCK_TOPIC]);
    let _locker = show_unlock_prompt(&core);
    lock.state_when(UNLOCK_TOPIC, unlock_is("waiting"));
    eventually(LONG_WAIT, || machine.reader.claimed());
    asked(&core, "fingerprint.set", json!({"unlock": false})).unwrap();
    lock.state_when(UNLOCK_TOPIC, unlock_is("switched-off"));
    eventually(LONG_WAIT, || !machine.reader.claimed());
    asked(&core, "fingerprint.set", json!({"unlock": true})).unwrap();
    lock.state_when(UNLOCK_TOPIC, unlock_is("waiting"));
    eventually(LONG_WAIT, || machine.reader.claimed());
}

#[test]
fn locking_ends_a_removal_waiting_on_its_password() {
    let reader = Reader::with_prints(&["left-thumb", "right-thumb"]);
    *reader.held_asks.lock().unwrap() = Some(Arc::new(Notify::new()));
    let machine = Machine::new("remove-locked", true).with_fprintd(Arc::clone(&reader));
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    page.state_when(TOPIC, is_ready);
    let mut remover = core.client(Role::Ctl);
    let removing = thread::spawn(move || {
        remover
            .call("fingerprint.remove", json!({"slot": "left-thumb"}))
            .unwrap()
            .map_err(|error| (error.code, error.msg))
    });
    page.state_when(TOPIC, |state| state["removing"] == json!(["left-thumb"]));
    eventually(LONG_WAIT, || reader.claimed());
    let mut locker = core.client(Role::Ui);
    locker
        .call("ui.shown", json!({"surfaces": ["lock"]}))
        .unwrap()
        .unwrap();
    assert_eq!(
        removing.join().unwrap(),
        Err(("canceled".into(), LOCKED_FIRST.into()))
    );
    let state = page.state_when(TOPIC, |state| state["removing"] == json!([]));
    assert_eq!(state["prints"].as_array().unwrap().len(), 2);
    eventually(LONG_WAIT, || !reader.claimed());
    assert_eq!(machine.called("Dropped"), 1, "{:?}", machine.calls());
}

#[test]
fn a_removal_the_lock_cancels_after_fprintd_deleted_the_print_counts_as_done() {
    let reader = Reader::with_prints(&["left-thumb", "right-thumb"]);
    *reader.held_answers.lock().unwrap() = Some(Arc::new(Notify::new()));
    let machine =
        Machine::new("remove-deleted-then-locked", true).with_fprintd(Arc::clone(&reader));
    fs::write(
        machine.root.join("config/mars/settings.toml"),
        "[fingerprint.names]\nleft-thumb = \"Desk\"\nright-thumb = \"Home\"\n",
    )
    .unwrap();
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    page.state_when(TOPIC, is_ready);
    let mut remover = core.client(Role::Ctl);
    let removing = thread::spawn(move || {
        remover
            .call("fingerprint.remove", json!({"slot": "left-thumb"}))
            .unwrap()
            .map_err(|error| (error.code, error.msg))
    });
    eventually(LONG_WAIT, || reader.enrolled.lock().unwrap().len() == 1);
    let mut locker = core.client(Role::Ui);
    locker
        .call("ui.shown", json!({"surfaces": ["lock"]}))
        .unwrap()
        .unwrap();
    assert_eq!(removing.join().unwrap(), Ok(json!({})));
    let state = page.state_when(TOPIC, |state| {
        state["prints"].as_array().unwrap().len() == 1
    });
    assert_eq!(state["prints"][0]["name"], "Home");
    eventually(LONG_WAIT, || !machine.settings().contains("Desk"));
}

#[test]
fn a_name_kept_for_a_print_gone_from_fprintd_is_forgotten() {
    let machine =
        Machine::new("names-of-gone", true).with_fprintd(Reader::with_prints(&["right-thumb"]));
    fs::write(
        machine.root.join("config/mars/settings.toml"),
        "[fingerprint.names]\nleft-thumb = \"Desk\"\nright-thumb = \"Home\"\n",
    )
    .unwrap();
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC]);
    let state = page.state_when(TOPIC, is_ready);
    assert_eq!(state["prints"][0]["name"], "Home");
    eventually(LONG_WAIT, || !machine.settings().contains("Desk"));
    assert!(machine.settings().contains("right-thumb = \"Home\""));
}

#[test]
fn a_reader_the_list_calls_unsupported_is_used_once_fprintd_serves_it() {
    let machine =
        Machine::new("unsupported", false).with_fprintd(Reader::with_prints(&["right-thumb"]));
    plug(&machine.root, "1c7a", "05a6");
    let core = machine.core();
    let mut page = Follower::of(&core, &[TOPIC, READER_TOPIC]);
    assert_eq!(
        page.state_when(READER_TOPIC, |state| state["reader"] == "supported"),
        json!({"reader": "supported", "usb": "1c7a:05a6", "listed": true})
    );
    page.state_when(TOPIC, is_ready);
    let mut lock = Follower::of(&core, &[UNLOCK_TOPIC]);
    let _locker = show_unlock_prompt(&core);
    lock.state_when(UNLOCK_TOPIC, unlock_is("waiting"));
    eventually(LONG_WAIT, || machine.reader.claimed());
}

#[test]
fn a_reader_the_list_calls_unsupported_stays_so_without_fprintd() {
    let machine = Machine::new("unsupported-no-fprintd", false);
    plug(&machine.root, "1c7a", "05a6");
    let core = machine.core();
    let mut page = Follower::of(&core, &[READER_TOPIC]);
    page.heard_until_quiet();
    assert_eq!(
        page.state_when(READER_TOPIC, |_| true),
        json!({"reader": "unsupported", "usb": "1c7a:05a6", "listed": true})
    );
}

#[test]
fn a_device_the_list_doesnt_name_never_wakes_fprintd() {
    let machine =
        Machine::new("unlisted", false).with_fprintd(Reader::with_prints(&["right-thumb"]));
    plug(&machine.root, "1c7a", "05a7");
    let core = machine.core();
    let mut page = Follower::of(&core, &[READER_TOPIC]);
    page.heard_until_quiet();
    assert_eq!(
        page.state_when(READER_TOPIC, |_| true),
        json!({"reader": "none", "listed": false})
    );
    assert_eq!(
        machine.called("GetDefaultDevice"),
        0,
        "{:?}",
        machine.calls()
    );
}
