#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::env;
use std::fs;
use std::io::BufRead;
use std::io::BufReader;
use std::io::Write;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process;
use std::sync::Arc;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use common::{Core, LONG_WAIT, remove_dir_if_present, until};
use mars_core_proto::Role;
use mars_core_proto::client::Client;
use mars_core_proto::mirror::Mirror;
use serde_json::{Value, json};

const TOPIC: &str = "firewall";

fn link_row() -> Value {
    json!({
        "id": "app:Mars Link",
        "name": "Mars Link",
        "about": "Phones and tablets you paired find and reach this computer",
        "ports": ["41000:41255/tcp", "41000:41255/udp"],
        "from": ["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16"],
        "place": "",
    })
}

#[derive(Default)]
struct Helper {
    on: bool,
    blocked: bool,
    refusal: Option<&'static str>,
    writes: Option<PathBuf>,
    heard: Vec<String>,
}

impl Helper {
    fn answer(&mut self, request: &str) -> String {
        self.heard.push(request.to_string());
        if request == "status" {
            let state = json!({"on": self.on, "blocked": self.blocked, "allowed": [link_row()]});
            return format!("ok {state}");
        }
        if let Some(refusal) = self.refusal {
            return refusal.to_string();
        }
        match request {
            "on" => self.on = true,
            "off" => self.on = false,
            "block" => self.blocked = true,
            "unblock" => self.blocked = false,
            _ => return "refused: not a firewall request".to_string(),
        }
        if let Some(rules) = &self.writes {
            fs::write(rules, request).unwrap();
        }
        "ok".to_string()
    }
}

struct Machine {
    root: PathBuf,
    helper: Arc<Mutex<Helper>>,
}

impl Machine {
    fn new(case: &str) -> Machine {
        let root = env::temp_dir().join(format!("mars-core-firewall-{case}-{}", process::id()));
        remove_dir_if_present(&root);
        fs::create_dir_all(root.join("etc/ufw")).unwrap();
        fs::create_dir_all(root.join("run/mars")).unwrap();
        Machine {
            root,
            helper: Arc::default(),
        }
    }

    fn with_helper(self) -> Machine {
        let listener = UnixListener::bind(self.root.join("run/mars/firewall.sock")).unwrap();
        let helper = Arc::clone(&self.helper);
        thread::spawn(move || {
            for caller in listener.incoming() {
                let mut caller = caller.unwrap();
                let mut request = String::new();
                BufReader::new(&caller).read_line(&mut request).unwrap();
                let answer = helper.lock().unwrap().answer(request.trim_end());
                writeln!(caller, "{answer}").unwrap();
            }
        });
        self
    }

    fn core(&self, extra: &[&str]) -> Core {
        let mut args = vec!["--modules", "firewall"];
        args.extend_from_slice(extra);
        Core::start_with(&args, &[("MARS_SYSROOT", self.root.to_str().unwrap())])
    }

    fn statuses_heard(&self) -> usize {
        let helper = self.helper.lock().unwrap();
        helper
            .heard
            .iter()
            .filter(|request| *request == "status")
            .count()
    }

    fn changes_heard(&self) -> Vec<String> {
        let helper = self.helper.lock().unwrap();
        helper
            .heard
            .iter()
            .filter(|request| *request != "status")
            .cloned()
            .collect()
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
}

impl Follower {
    fn of(core: &Core) -> Follower {
        let mut client = core.client(Role::Ctl);
        client.sub(&[TOPIC]).unwrap().unwrap();
        Follower {
            client,
            mirror: Mirror::new(),
        }
    }

    fn state_when(&mut self, wanted: impl Fn(&Value) -> bool) -> Value {
        loop {
            if let Some(state) = self.mirror.get(TOPIC)
                && wanted(state)
            {
                return state.clone();
            }
            let msg = until(&mut self.client, LONG_WAIT, |_| true);
            self.mirror.apply(&msg).ok();
        }
    }
}

fn is_read(state: &Value) -> bool {
    state["read"] == true
}

#[test]
fn following_reads_the_state_the_root_helper_gives() {
    let machine = Machine::new("read").with_helper();
    machine.helper.lock().unwrap().on = true;
    let core = machine.core(&["--observe"]);

    let state = Follower::of(&core).state_when(is_read);

    assert_eq!(state["on"], true);
    assert_eq!(state["blocked"], false);
    assert_eq!(state["allowed"], json!([link_row()]));
    assert_eq!(state["unavailable"], Value::Null);
    assert_eq!(state["changing"], json!([]));
}

#[test]
fn an_observing_core_changes_nothing() {
    let machine = Machine::new("observe").with_helper();
    let core = machine.core(&["--observe"]);

    let refused = core
        .client(Role::Ctl)
        .call("firewall.set", json!({"on": false}))
        .unwrap()
        .unwrap_err();

    assert_eq!(refused.code, "denied");
    assert!(machine.changes_heard().is_empty());
}

#[test]
fn blocking_and_turning_on_go_in_that_order_and_the_state_shows_both() {
    let machine = Machine::new("set").with_helper();
    let core = machine.core(&[]);
    let mut follower = Follower::of(&core);
    follower.state_when(is_read);

    core.client(Role::Ctl)
        .call("firewall.set", json!({"on": true, "blocked": true}))
        .unwrap()
        .unwrap();

    assert_eq!(machine.changes_heard(), ["block", "on"]);
    let state = follower.state_when(|state| state["blocked"] == true);
    assert_eq!(state["on"], true);
    assert_eq!(state["changing"], json!([]));
}

#[test]
fn a_refused_change_is_denied_and_changes_nothing_shown() {
    let machine = Machine::new("denied").with_helper();
    machine.helper.lock().unwrap().refusal = Some("denied");
    let core = machine.core(&[]);

    let refused = core
        .client(Role::Ctl)
        .call("firewall.set", json!({"blocked": true}))
        .unwrap()
        .unwrap_err();

    assert_eq!(refused.code, "denied");
    let state = Follower::of(&core).state_when(is_read);
    assert_eq!(state["blocked"], false);
}

#[test]
fn an_unknown_key_is_a_bad_request() {
    let machine = Machine::new("bad").with_helper();
    let core = machine.core(&[]);

    let refused = core
        .client(Role::Ctl)
        .call("firewall.set", json!({"open": true}))
        .unwrap()
        .unwrap_err();

    assert_eq!(refused.code, "bad_request");
    assert!(machine.changes_heard().is_empty());
}

#[test]
fn a_change_made_elsewhere_shows_while_followed() {
    let machine = Machine::new("elsewhere").with_helper();
    let core = machine.core(&["--observe"]);
    let mut follower = Follower::of(&core);
    follower.state_when(is_read);

    machine.helper.lock().unwrap().on = true;
    fs::write(machine.root.join("etc/ufw/ufw.conf"), "ENABLED=yes\n").unwrap();

    follower.state_when(|state| state["on"] == true);
}

#[test]
fn without_the_root_helper_the_state_says_how_to_set_it_up() {
    let machine = Machine::new("missing");
    let core = machine.core(&["--observe"]);

    let state = Follower::of(&core).state_when(is_read);

    assert_eq!(
        state["unavailable"],
        "Firewall control isn't set up yet: run setup.sh."
    );
    assert_eq!(state["allowed"], json!([]));
}

#[test]
fn its_own_change_is_read_once_though_ufw_writes_its_files() {
    let machine = Machine::new("own").with_helper();
    machine.helper.lock().unwrap().writes = Some(machine.root.join("etc/ufw/user.rules"));
    let core = machine.core(&[]);
    let mut follower = Follower::of(&core);
    follower.state_when(is_read);

    core.client(Role::Ctl)
        .call("firewall.set", json!({"blocked": true}))
        .unwrap()
        .unwrap();
    thread::sleep(Duration::from_millis(600));

    assert_eq!(machine.statuses_heard(), 2);
}
