#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::collections::VecDeque;
use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{Bus, BusKind, Core, LONG_WAIT, eventually, remove_dir_if_present, snap, until};
use mars_core_proto::Role;
use mars_core_proto::msg::FromCore;
use serde_json::json;
use zbus::Connection;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::OwnedObjectPath;

const RIGHT: &str = "right";
const DEVICE_PATH: &str = "/net/reactivated/Fprint/Device/0";
const STATUS_AFTER: Duration = Duration::from_millis(50);

struct PamDir {
    dir: PathBuf,
}

impl PamDir {
    fn new(service: impl FnOnce(&Path) -> String) -> PamDir {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = env::temp_dir().join(format!(
            "mars-core-pam-{}-{}",
            process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        remove_dir_if_present(&dir);
        fs::create_dir_all(&dir).unwrap();
        let body = service(&dir);
        fs::write(dir.join("mars-lock"), body).unwrap();
        PamDir { dir }
    }

    fn checking_for_right() -> PamDir {
        PamDir::new(|dir| {
            let check = dir.join("check");
            fs::write(
                &check,
                format!(
                    "#!/bin/sh\nread -r said\necho checked >> {}\n[ \"$said\" = {RIGHT} ]\n",
                    dir.join("calls").display()
                ),
            )
            .unwrap();
            fs::set_permissions(&check, fs::Permissions::from_mode(0o755)).unwrap();
            format!(
                "auth requisite pam_exec.so expose_authtok quiet {}\n",
                check.display()
            )
        })
    }

    fn checks(&self) -> usize {
        fs::read_to_string(self.dir.join("calls")).map_or(0, |calls| calls.lines().count())
    }

    fn core(&self, extra_args: &[&str]) -> Core {
        let mut args = vec!["--modules", "lock"];
        args.extend_from_slice(extra_args);
        Core::start_with(&args, &[("MARS_PAM_DIR", self.dir.to_str().unwrap())])
    }
}

impl Drop for PamDir {
    fn drop(&mut self) {
        remove_dir_if_present(&self.dir);
    }
}

#[test]
fn the_right_password_passes_and_a_wrong_one_is_refused() {
    let pam = PamDir::checking_for_right();
    let core = pam.core(&[]);
    let mut ui = core.client(Role::Ui);
    assert_eq!(
        ui.call("lock.check", json!({"secret": RIGHT}))
            .unwrap()
            .unwrap(),
        json!({})
    );
    let refused = ui
        .call("lock.check", json!({"secret": "wrong"}))
        .unwrap()
        .unwrap_err();
    assert_eq!(refused.code, "refused");
    assert_eq!(refused.msg, "Authentication failed");
    assert_eq!(pam.checks(), 2);
}

#[test]
fn an_empty_password_never_reaches_pam() {
    let pam = PamDir::checking_for_right();
    let core = pam.core(&[]);
    let mut ui = core.client(Role::Ui);
    let refused = ui
        .call("lock.check", json!({"secret": ""}))
        .unwrap()
        .unwrap_err();
    assert_eq!(refused.code, "bad_request");
    assert_eq!(pam.checks(), 0);
}

#[test]
fn an_observing_core_runs_no_pam() {
    let pam = PamDir::checking_for_right();
    let core = pam.core(&["--observe"]);
    let mut ui = core.client(Role::Ui);
    let refused = ui
        .call("lock.check", json!({"secret": RIGHT}))
        .unwrap()
        .unwrap_err();
    assert_eq!(refused.code, "denied");
    assert_eq!(pam.checks(), 0);
}

#[test]
fn what_pam_says_becomes_the_refusal() {
    let pam = PamDir::new(|_| {
        "auth requisite pam_echo.so The account is locked due to 3 failed logins.\n\
         auth requisite pam_deny.so\n"
            .into()
    });
    let core = pam.core(&[]);
    let mut ui = core.client(Role::Ui);
    let refused = ui
        .call("lock.check", json!({"secret": RIGHT}))
        .unwrap()
        .unwrap_err();
    assert_eq!(refused.msg, "The account is locked due to 3 failed logins.");
}

#[derive(Default)]
struct Reader {
    outcomes: Mutex<VecDeque<&'static str>>,
    calls: Mutex<Vec<String>>,
}

impl Reader {
    fn log(&self, call: &str) {
        self.calls.lock().unwrap().push(call.to_string());
    }
}

struct Manager;

#[zbus::interface(name = "net.reactivated.Fprint.Manager")]
#[expect(
    clippy::unused_self,
    reason = "zbus serves a fake's methods through &self"
)]
impl Manager {
    fn get_default_device(&self) -> OwnedObjectPath {
        OwnedObjectPath::try_from(DEVICE_PATH).unwrap()
    }
}

struct Device {
    reader: Arc<Reader>,
}

#[zbus::interface(name = "net.reactivated.Fprint.Device")]
impl Device {
    fn claim(&self, user: &str) {
        self.reader.log(&format!("Claim {user}"));
    }

    fn release(&self) {
        self.reader.log("Release");
    }

    fn verify_stop(&self) {
        self.reader.log("VerifyStop");
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "zbus hands a method its arguments owned"
    )]
    fn verify_start(&self, finger: &str, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        self.reader.log(&format!("VerifyStart {finger}"));
        let Some(outcome) = self.reader.outcomes.lock().unwrap().pop_front() else {
            return;
        };
        let emitter = emitter.to_owned();
        tokio::spawn(async move {
            tokio::time::sleep(STATUS_AFTER).await;
            Device::verify_status(&emitter, outcome, true)
                .await
                .unwrap();
        });
    }

    #[zbus(signal)]
    async fn verify_status(
        emitter: &SignalEmitter<'_>,
        result: &str,
        done: bool,
    ) -> zbus::Result<()>;
}

async fn serve_reader(address: &str, reader: Arc<Reader>) -> Connection {
    zbus::connection::Builder::address(address)
        .unwrap()
        .name("net.reactivated.Fprint")
        .unwrap()
        .serve_at("/net/reactivated/Fprint/Manager", Manager)
        .unwrap()
        .serve_at(DEVICE_PATH, Device { reader })
        .unwrap()
        .build()
        .await
        .unwrap()
}

#[test]
fn the_reader_keeps_going_past_a_miss_and_a_driver_error_until_a_match() {
    let bus = Bus::start(BusKind::System);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let reader = Arc::new(Reader {
        outcomes: Mutex::new(VecDeque::from([
            "verify-no-match",
            "verify-unknown-error",
            "verify-match",
        ])),
        calls: Mutex::default(),
    });
    let _fprintd = runtime.block_on(serve_reader(&bus.address, Arc::clone(&reader)));
    let core = Core::start_with(
        &["--modules", "lock"],
        &[("DBUS_SYSTEM_BUS_ADDRESS", &bus.address)],
    );
    let mut ui = core.client(Role::Ui);
    ui.sub(&["lock.events"]).unwrap().unwrap();
    assert_eq!(snap(&core.socket(), "lock")["fingerprint"], "off");
    assert!(reader.calls.lock().unwrap().is_empty());

    ui.call("ui.shown", json!({"surfaces": ["lock", "unlock"]}))
        .unwrap()
        .unwrap();
    let missed = until(
        &mut ui,
        LONG_WAIT,
        |m| matches!(m, FromCore::Ev { ev, .. } if ev == "lock.missed"),
    );
    assert!(
        matches!(&missed, FromCore::Ev { data, .. } if data["message"] == "Fingerprint did not match"),
        "{missed:?}"
    );
    let next = until(
        &mut ui,
        LONG_WAIT,
        |m| matches!(m, FromCore::Ev { ev, .. } if ev == "lock.missed" || ev == "lock.matched"),
    );
    assert!(
        matches!(&next, FromCore::Ev { ev, .. } if ev == "lock.matched"),
        "the driver error counted as a miss: {next:?}"
    );
    eventually(LONG_WAIT, || {
        reader.calls.lock().unwrap().last().map(String::as_str) == Some("Release")
    });
    let calls = reader.calls.lock().unwrap().clone();
    assert_eq!(calls[0], "Claim ");
    assert_eq!(
        calls
            .iter()
            .filter(|call| call.as_str() == "VerifyStart any")
            .count(),
        3,
        "{calls:?}"
    );
    eventually(LONG_WAIT, || {
        snap(&core.socket(), "lock")["fingerprint"] == "off"
    });
}
