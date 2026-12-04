#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]
#![expect(
    clippy::used_underscore_binding,
    reason = "zbus's interface macro passes on the fakes' arguments they ignore"
)]

pub mod common;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use common::{Bus, BusKind, Core, LONG_WAIT, calls, eventually, logging_script, snap};
use mars_core_proto::Role;
use mars_core_proto::client::Client;
use serde_json::{Value, json};
use tokio::runtime::Runtime;
use tokio::task::JoinHandle;
use zbus::Connection;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value as ZValue};

const AGENT_PATH: &str = "/com/marslinux/Shell/PolkitAgent";
const AGENT_INTERFACE: &str = "org.freedesktop.PolicyKit1.AuthenticationAgent";
const CANCELLED: &str = "org.freedesktop.PolicyKit1.Error.Cancelled";
const SESSION_ID: &str = "7";
const RIGHT_PASSWORD: &str = "right";
const PROMPT_POLL: Duration = Duration::from_millis(20);
const NO_UI_GRACE: Duration = Duration::from_secs(15);
const MESSAGE: &str = "Authentication is needed to run `/usr/bin/true' as the super user";

#[derive(Clone, Debug)]
struct Registered {
    sender: String,
    session: String,
    path: String,
}

#[derive(Default)]
struct Authority {
    registered: Arc<Mutex<Vec<Registered>>>,
}

#[zbus::interface(name = "org.freedesktop.PolicyKit1.Authority")]
impl Authority {
    #[expect(
        clippy::needless_pass_by_value,
        reason = "zbus hands a method its arguments owned"
    )]
    fn register_authentication_agent(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        subject: (String, HashMap<String, OwnedValue>),
        _locale: String,
        path: String,
    ) {
        let session = String::try_from(subject.1["session-id"].try_clone().unwrap()).unwrap();
        self.registered.lock().unwrap().push(Registered {
            sender: header.sender().unwrap().to_string(),
            session: format!("{} {session}", subject.0),
            path,
        });
    }
}

struct Logind;

#[zbus::interface(name = "org.freedesktop.login1.Manager")]
#[expect(
    clippy::unused_self,
    reason = "zbus serves a fake's methods through &self"
)]
impl Logind {
    #[zbus(name = "GetSessionByPID")]
    fn get_session_by_pid(&self, _pid: u32) -> zbus::fdo::Result<OwnedObjectPath> {
        Err(zbus::fdo::Error::Failed(
            "PID does not belong to any known session".into(),
        ))
    }

    fn get_user(&self, uid: u32) -> OwnedObjectPath {
        OwnedObjectPath::try_from(format!("/org/freedesktop/login1/user/_{uid}")).unwrap()
    }
}

struct LoginUser;

#[zbus::interface(name = "org.freedesktop.login1.User")]
#[expect(
    clippy::unused_self,
    reason = "zbus serves a fake's properties through &self"
)]
impl LoginUser {
    #[zbus(property)]
    fn display(&self) -> (String, OwnedObjectPath) {
        (
            SESSION_ID.into(),
            OwnedObjectPath::try_from("/org/freedesktop/login1/session/_37").unwrap(),
        )
    }
}

struct World {
    runtime: Runtime,
    polkitd: Connection,
    registered: Arc<Mutex<Vec<Registered>>>,
    helper_dir: PathBuf,
    core: Core,
    _bus: Bus,
}

fn uid() -> u32 {
    rustix::process::getuid().as_raw()
}

fn write_fake_helper(dir: &Path) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let body = format!(
        r#"echo $$ > {dir}/helper.pid
read cookie
echo "cookie $cookie" >> {dir}/calls
[ -e {dir}/asked ] || echo 'PAM_TEXT_INFO Place your finger on the reader'
touch {dir}/asked
echo 'PAM_PROMPT_ECHO_OFF Password: '
read answer || exit 0
echo "answer $answer" >> {dir}/calls
if [ "$answer" = {RIGHT_PASSWORD} ]; then echo SUCCESS; else echo FAILURE; fi
"#,
        dir = dir.display()
    );
    logging_script(dir, "helper", &body);
    dir.join("helper")
}

async fn serve_fakes(address: &str, registered: Arc<Mutex<Vec<Registered>>>) -> Connection {
    let uid = uid();
    zbus::connection::Builder::address(address)
        .unwrap()
        .name("org.freedesktop.PolicyKit1")
        .unwrap()
        .name("org.freedesktop.login1")
        .unwrap()
        .serve_at(
            "/org/freedesktop/PolicyKit1/Authority",
            Authority { registered },
        )
        .unwrap()
        .serve_at("/org/freedesktop/login1", Logind)
        .unwrap()
        .serve_at(format!("/org/freedesktop/login1/user/_{uid}"), LoginUser)
        .unwrap()
        .build()
        .await
        .unwrap()
}

impl World {
    fn start(name: &str, extra_args: &[&str]) -> World {
        let bus = Bus::start(BusKind::System);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let registered: Arc<Mutex<Vec<Registered>>> = Arc::default();
        let polkitd = runtime.block_on(serve_fakes(&bus.address, Arc::clone(&registered)));
        let helper_dir = bus.dir.join(format!("helper-{name}"));
        let helper = write_fake_helper(&helper_dir);
        let mut args = vec!["--modules", "polkit"];
        args.extend_from_slice(extra_args);
        let core = Core::start_with(
            &args,
            &[
                ("DBUS_SYSTEM_BUS_ADDRESS", &bus.address),
                ("MARS_POLKIT_HELPER", helper.to_str().unwrap()),
            ],
        );
        World {
            runtime,
            polkitd,
            registered,
            helper_dir,
            core,
            _bus: bus,
        }
    }

    fn agent(&self) -> Registered {
        eventually(LONG_WAIT, || !self.registered.lock().unwrap().is_empty());
        self.registered.lock().unwrap()[0].clone()
    }

    fn begin(&self, cookie: &str) -> JoinHandle<Result<(), String>> {
        let agent = self.agent();
        let polkitd = self.polkitd.clone();
        let cookie = cookie.to_string();
        self.runtime.spawn(async move {
            let details = HashMap::from([("command_line", "/usr/bin/true")]);
            let identities: Vec<(&str, HashMap<&str, ZValue<'_>>)> = vec![
                ("unix-group", HashMap::from([("gid", ZValue::from(10_u32))])),
                ("unix-user", HashMap::from([("uid", ZValue::from(uid()))])),
            ];
            let body = (
                "org.freedesktop.policykit.exec",
                MESSAGE,
                "",
                details,
                cookie.as_str(),
                identities,
            );
            polkitd
                .call_method(
                    Some(agent.sender.as_str()),
                    ObjectPath::try_from(agent.path.as_str()).unwrap(),
                    Some(AGENT_INTERFACE),
                    "BeginAuthentication",
                    &body,
                )
                .await
                .map(|_| ())
                .map_err(|error| match error {
                    zbus::Error::MethodError(name, _, _) => name.to_string(),
                    other => other.to_string(),
                })
        })
    }

    fn cancel(&self, cookie: &str) {
        let agent = self.agent();
        self.runtime
            .block_on(self.polkitd.call_method(
                Some(agent.sender.as_str()),
                ObjectPath::try_from(agent.path.as_str()).unwrap(),
                Some(AGENT_INTERFACE),
                "CancelAuthentication",
                &(cookie,),
            ))
            .unwrap();
    }

    fn verdict(&self, begun: JoinHandle<Result<(), String>>) -> Result<(), String> {
        self.runtime.block_on(begun).unwrap()
    }

    fn calls(&self) -> Vec<String> {
        calls(&self.helper_dir)
    }

    fn helper_pid(&self) -> String {
        fs::read_to_string(self.helper_dir.join("helper.pid"))
            .unwrap()
            .trim()
            .to_string()
    }

    fn prompts(&self) -> Vec<Value> {
        snap(&self.core.socket(), "prompts")
            .as_array()
            .cloned()
            .unwrap()
    }

    fn prompt_when(&self, wanted: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + LONG_WAIT;
        loop {
            let first = self.prompts().into_iter().next().unwrap_or(Value::Null);
            if !first.is_null() && wanted(&first) {
                return first;
            }
            assert!(
                Instant::now() < deadline,
                "the prompt stayed {first}; helper calls {:?}; core said:\n{}",
                self.calls(),
                self.core.log()
            );
            thread::sleep(PROMPT_POLL);
        }
    }

    fn asking(&self) -> Value {
        self.prompt_when(|prompt| prompt["phase"] == "asking")
    }
}

fn process_gone(pid: &str) -> bool {
    let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return true;
    };
    stat.split(") ")
        .nth(1)
        .is_some_and(|rest| rest.starts_with('Z'))
}

fn answer(ui: &mut Client, prompt: &Value, text: &str) {
    ui.call("prompt.answer", json!({"id": prompt["id"], "text": text}))
        .unwrap()
        .unwrap();
}

#[test]
fn registers_for_the_login_session_and_retries_a_wrong_password() {
    let world = World::start("retry", &[]);
    let agent = world.agent();
    assert_eq!(
        (agent.session.as_str(), agent.path.as_str()),
        ("unix-session 7", AGENT_PATH)
    );
    assert_eq!(snap(&world.core.socket(), "polkit")["agent"], "registered");
    let mut ui = world.core.client(Role::Ui);
    let begun = world.begin("cookie-1");
    let first = world.asking();
    assert_eq!(first["kind"], "auth");
    assert_eq!(first["message"], MESSAGE);
    assert_eq!(first["program"], "/usr/bin/true");
    assert_eq!(first["as_other"], Value::Null);
    assert_eq!(first["ask"], json!({"text": "Password: ", "echo": false}));
    assert_eq!(first["info"], "Place your finger on the reader");
    assert_eq!(first["failed"], 0);
    let refused = ui
        .call("prompt.answer", json!({"id": first["id"], "text": ""}))
        .unwrap()
        .unwrap_err();
    assert_eq!(refused.code, "bad_request");
    answer(&mut ui, &first, "wrong");
    let again = world.prompt_when(|p| p["failed"] == 1 && p["phase"] == "asking");
    assert_eq!(again["id"], first["id"]);
    assert_eq!(again["error"], "Incorrect password, try again");
    answer(&mut ui, &again, RIGHT_PASSWORD);
    assert_eq!(world.verdict(begun), Ok(()));
    assert!(world.prompts().is_empty());
    let user = whoami();
    assert_eq!(
        world.calls(),
        [
            format!("helper {user}"),
            "cookie cookie-1".into(),
            "answer wrong".into(),
            format!("helper {user}"),
            "cookie cookie-1".into(),
            format!("answer {RIGHT_PASSWORD}"),
        ]
    );
}

fn whoami() -> String {
    let passwd = fs::read_to_string("/etc/passwd").unwrap();
    let mine = uid().to_string();
    passwd
        .lines()
        .map(|line| line.split(':').collect::<Vec<_>>())
        .find(|fields| fields.get(2) == Some(&mine.as_str()))
        .map(|fields| fields[0].to_string())
        .unwrap()
}

#[test]
fn the_ui_cancelling_ends_the_helper_and_tells_polkitd() {
    let world = World::start("cancel", &[]);
    let mut ui = world.core.client(Role::Ui);
    let begun = world.begin("cookie-2");
    let asking = world.asking();
    let helper = world.helper_pid();
    ui.call("prompt.cancel", json!({"id": asking["id"]}))
        .unwrap()
        .unwrap();
    assert_eq!(world.verdict(begun), Err(CANCELLED.into()));
    assert!(world.prompts().is_empty());
    eventually(LONG_WAIT, || process_gone(&helper));
    assert!(!world.calls().iter().any(|call| call.starts_with("answer")));
}

#[test]
fn polkitd_cancelling_takes_the_prompt_away() {
    let world = World::start("polkitd-cancel", &[]);
    let _ui = world.core.client(Role::Ui);
    let begun = world.begin("cookie-3");
    world.asking();
    world.cancel("cookie-3");
    assert_eq!(world.verdict(begun), Err(CANCELLED.into()));
    assert!(world.prompts().is_empty());
}

#[test]
fn a_second_request_waits_for_the_first() {
    let world = World::start("queue", &[]);
    let mut ui = world.core.client(Role::Ui);
    let first = world.begin("cookie-a");
    let asking = world.asking();
    let second = world.begin("cookie-b");
    eventually(LONG_WAIT, || world.prompts().len() == 2);
    assert_eq!(world.prompts()[1]["phase"], "waiting");
    answer(&mut ui, &asking, RIGHT_PASSWORD);
    assert_eq!(world.verdict(first), Ok(()));
    let next = world.asking();
    assert_ne!(next["id"], asking["id"]);
    ui.call("prompt.cancel", json!({"id": next["id"]}))
        .unwrap()
        .unwrap();
    assert_eq!(world.verdict(second), Err(CANCELLED.into()));
    let cookies: Vec<String> = world
        .calls()
        .into_iter()
        .filter(|call| call.starts_with("cookie"))
        .collect();
    assert_eq!(cookies, ["cookie cookie-a", "cookie cookie-b"]);
}

#[test]
fn with_no_ui_it_dismisses_before_pam_starts() {
    let world = World::start("no-ui", &[]);
    let begun = world.begin("cookie-4");
    world.prompt_when(|prompt| prompt["phase"] == "waiting");
    let verdict = world.runtime.block_on(async {
        tokio::time::timeout(NO_UI_GRACE, begun)
            .await
            .unwrap()
            .unwrap()
    });
    assert_eq!(verdict, Err(CANCELLED.into()));
    assert!(world.calls().is_empty());
    assert!(world.prompts().is_empty());
}

#[test]
fn an_observing_core_never_registers() {
    let world = World::start("observe", &["--observe"]);
    eventually(LONG_WAIT, || {
        snap(&world.core.socket(), "polkit")["agent"] == "observing"
    });
    assert!(world.registered.lock().unwrap().is_empty());
}
