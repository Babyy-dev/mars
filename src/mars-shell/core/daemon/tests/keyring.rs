#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::process::{self, Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use common::{Bus, BusKind, Core, LONG_WAIT, die_with_parent, eventually, snap};
use futures_util::StreamExt;
use mars_core_proto::Role;
use mars_core_proto::client::Client;
use serde_json::{Value, json};
use tokio::runtime::Runtime;
use tokio::task::JoinHandle;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};
use zbus::{Connection, MatchRule, MessageStream};

const SECRETS: &str = "org.freedesktop.secrets";
const SERVICE_PATH: &str = "/org/freedesktop/secrets";
const SERVICE: &str = "org.freedesktop.Secret.Service";
const PROMPT: &str = "org.freedesktop.Secret.Prompt";
const COLLECTION: &str = "org.freedesktop.Secret.Collection";
const LOGIN_PATH: &str = "/org/freedesktop/secrets/collection/login";
const DEFAULT_ALIAS_PATH: &str = "/org/freedesktop/secrets/aliases/default";
const RIGHT_PASSWORD: &str = "right";
const PROMPT_POLL: Duration = Duration::from_millis(20);
const SYSTEM_PROMPTER: &str = "org.gnome.keyring.SystemPrompter";
const PROMPTER_PATH: &str = "/org/gnome/keyring/Prompter";
const PROMPTER: &str = "org.gnome.keyring.internal.Prompter";
const STRANGER_CALLBACK: &str = "/org/example/Callback";
const REFUSED_WITHIN: Duration = Duration::from_secs(2);

struct World {
    runtime: Runtime,
    client: Connection,
    core: Core,
    keyring: Child,
    _bus: Bus,
}

impl Drop for World {
    fn drop(&mut self) {
        if self.keyring.kill().is_ok() {
            self.keyring.wait().unwrap();
        }
    }
}

fn start_keyring(bus: &Bus) -> Child {
    let control = bus.dir.join("keyring-control");
    fs::create_dir_all(&control).unwrap();
    fs::set_permissions(&control, fs::Permissions::from_mode(0o700)).unwrap();
    let mut command = Command::new("gnome-keyring-daemon");
    command
        .args(["--foreground", "--components=secrets", "--unlock"])
        .arg(format!("--control-directory={}", control.display()))
        .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
        .env("XDG_DATA_HOME", bus.dir.join("data"))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    die_with_parent(&mut command);
    let mut keyring = command.spawn().expect("gnome-keyring-daemon starts");
    keyring
        .stdin
        .take()
        .unwrap()
        .write_all(RIGHT_PASSWORD.as_bytes())
        .unwrap();
    keyring
}

impl World {
    fn start() -> World {
        let bus = Bus::start(BusKind::Session);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let keyring = start_keyring(&bus);
        let client = runtime.block_on(async {
            zbus::connection::Builder::address(bus.address.as_str())
                .unwrap()
                .build()
                .await
                .unwrap()
        });
        let world_client = client.clone();
        eventually(LONG_WAIT, || {
            runtime.block_on(locked(&world_client)) == Some(false)
        });
        runtime.block_on(lock(&client));
        let core = Core::start_with(
            &["--modules", "keyring"],
            &[("DBUS_SESSION_BUS_ADDRESS", &bus.address)],
        );
        eventually(LONG_WAIT, || {
            snap(&core.socket(), "keyring")["prompter"] == "ours"
        });
        World {
            runtime,
            client,
            core,
            keyring,
            _bus: bus,
        }
    }

    fn unlock(&self, path: &'static str) -> JoinHandle<bool> {
        let client = self.client.clone();
        self.runtime.spawn(async move {
            let service = zbus::Proxy::new(&client, SECRETS, SERVICE_PATH, SERVICE)
                .await
                .unwrap();
            let unlocking = OwnedObjectPath::try_from(path).unwrap();
            let (_, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) =
                service.call("Unlock", &(vec![unlocking],)).await.unwrap();
            let completed = MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .interface(PROMPT)
                .unwrap()
                .member("Completed")
                .unwrap()
                .path(prompt.clone())
                .unwrap()
                .build();
            let mut signals = MessageStream::for_match_rule(completed, &client, None)
                .await
                .unwrap();
            let prompting = zbus::Proxy::new(&client, SECRETS, prompt, PROMPT)
                .await
                .unwrap();
            prompting.call::<_, _, ()>("Prompt", &("",)).await.unwrap();
            let signal = signals.next().await.unwrap().unwrap();
            let (dismissed, _): (bool, OwnedValue) = signal.body().deserialize().unwrap();
            dismissed
        })
    }

    fn locked(&self) -> Option<bool> {
        self.runtime.block_on(locked(&self.client))
    }

    fn prompt_when(&self, wanted: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + LONG_WAIT;
        loop {
            let prompts = snap(&self.core.socket(), "prompts");
            let first = prompts
                .as_array()
                .unwrap()
                .first()
                .cloned()
                .unwrap_or(Value::Null);
            if !first.is_null() && wanted(&first) {
                return first;
            }
            assert!(
                Instant::now() < deadline,
                "the prompt stayed {first}; core said:\n{}",
                self.core.log()
            );
            thread::sleep(PROMPT_POLL);
        }
    }

    fn no_prompt_left(&self) {
        eventually(LONG_WAIT, || {
            snap(&self.core.socket(), "prompts")
                .as_array()
                .unwrap()
                .is_empty()
        });
    }
}

async fn locked(client: &Connection) -> Option<bool> {
    let login = zbus::Proxy::new(client, SECRETS, LOGIN_PATH, COLLECTION)
        .await
        .ok()?;
    login.get_property("Locked").await.ok()
}

async fn lock(client: &Connection) {
    let service = zbus::Proxy::new(client, SECRETS, SERVICE_PATH, SERVICE)
        .await
        .unwrap();
    let login = OwnedObjectPath::try_from(LOGIN_PATH).unwrap();
    let _: (Vec<OwnedObjectPath>, OwnedObjectPath) =
        service.call("Lock", &(vec![login],)).await.unwrap();
}

fn answer(ui: &mut Client, prompt: &Value, text: &str) {
    ui.call("prompt.answer", json!({"id": prompt["id"], "text": text}))
        .unwrap()
        .unwrap();
}

#[test]
fn unlocks_the_keyring_naming_the_app_that_asked_after_a_wrong_password() {
    let world = World::start();
    let mut ui = world.core.client(Role::Ui);
    let unlocking = world.unlock(LOGIN_PATH);
    let first = world.prompt_when(|prompt| {
        prompt["phase"] == "asking"
            && !prompt["requester"].is_null()
            && !prompt["keyring"].is_null()
    });
    assert_eq!(first["kind"], "auth");
    assert_eq!(first["source"], "keyring");
    assert_eq!(first["keyring"], "login", "{first}");
    assert_eq!(first["ask"], json!({"echo": false, "new": false}));
    assert_eq!(first["confirm"], false);
    assert_eq!(first["failed"], 0);
    assert_eq!(first["requester"]["pid"], process::id());
    answer(&mut ui, &first, "wrong");
    let again = world.prompt_when(|prompt| prompt["failed"] == 1 && prompt["phase"] == "asking");
    assert!(again["error"].is_string(), "{again}");
    assert_eq!(again["id"], first["id"]);
    answer(&mut ui, &again, RIGHT_PASSWORD);
    let dismissed = world.runtime.block_on(unlocking).unwrap();
    assert!(!dismissed);
    assert_eq!(world.locked(), Some(false));
    world.no_prompt_left();
}

#[test]
fn cancel_leaves_the_keyring_locked_and_an_alias_names_its_keyring() {
    let world = World::start();
    let mut ui = world.core.client(Role::Ui);
    let unlocking = world.unlock(DEFAULT_ALIAS_PATH);
    let asking =
        world.prompt_when(|prompt| prompt["phase"] == "asking" && !prompt["keyring"].is_null());
    assert_eq!(asking["keyring"], "login");
    ui.call("prompt.cancel", json!({"id": asking["id"]}))
        .unwrap()
        .unwrap();
    let dismissed = world.runtime.block_on(unlocking).unwrap();
    assert!(dismissed);
    assert_eq!(world.locked(), Some(true));
    world.no_prompt_left();
}

#[test]
fn a_prompt_begun_by_anyone_but_gnome_keyring_is_refused_at_once() {
    let world = World::start();
    let refused = world.runtime.block_on(async {
        let prompter = zbus::Proxy::new(&world.client, SYSTEM_PROMPTER, PROMPTER_PATH, PROMPTER)
            .await
            .unwrap();
        let callback = OwnedObjectPath::try_from(STRANGER_CALLBACK).unwrap();
        tokio::time::timeout(
            REFUSED_WITHIN,
            prompter.call::<_, _, ()>("BeginPrompting", &(callback,)),
        )
        .await
        .expect("a refused BeginPrompting gets an answer")
        .unwrap_err()
    });
    let zbus::Error::MethodError(name, _, _) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(name.as_str(), "org.freedesktop.DBus.Error.AccessDenied");
    assert!(
        world.core.log().contains("isn't gnome-keyring"),
        "{}",
        world.core.log()
    );
    let mut ui = world.core.client(Role::Ui);
    let unlocking = world.unlock(LOGIN_PATH);
    let asking = world.prompt_when(|prompt| prompt["phase"] == "asking");
    ui.call("prompt.cancel", json!({"id": asking["id"]}))
        .unwrap()
        .unwrap();
    assert!(world.runtime.block_on(unlocking).unwrap());
    world.no_prompt_left();
}
