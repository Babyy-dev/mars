#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU32, Ordering};

use common::{Core, remove_dir_if_present, snap};
use mars_core_proto::Role;
use serde_json::json;

const RIGHT: &str = "right";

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

#[test]
fn the_lock_state_says_only_whether_a_password_is_being_checked() {
    let pam = PamDir::checking_for_right();
    let core = pam.core(&[]);
    assert_eq!(
        snap(&core.socket(), "lock"),
        json!({"ready": true, "checking": false})
    );
}
