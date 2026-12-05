#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::env;
use std::fs;
use std::process;

use common::{Core, LONG_WAIT, is_published_snap, remove_dir_if_present, snap, until};
use mars_core_proto::Role;
use mars_core_proto::mirror::Mirror;
use serde_json::{Value, json};

const CHAT: &str = "[Desktop Entry]\nType=Application\nName=Alice's Chat\nExec=/bin/sh -c true\n";

#[test]
fn an_observing_core_lists_what_opens_at_login_and_changes_none_of_it() {
    let root = env::temp_dir().join(format!("mars-core-startup-{}", process::id()));
    remove_dir_if_present(&root);
    let autostart = root.join("config/autostart");
    fs::create_dir_all(&autostart).unwrap();
    fs::create_dir_all(root.join("etc/autostart")).unwrap();
    fs::write(autostart.join("chat.desktop"), CHAT).unwrap();
    let config = root.join("config");
    let config_dirs = root.join("etc");
    let core = Core::start_with(
        &["--modules", "startup", "--observe"],
        &[
            ("XDG_CONFIG_HOME", config.to_str().unwrap()),
            ("XDG_CONFIG_DIRS", config_dirs.to_str().unwrap()),
            ("XDG_CURRENT_DESKTOP", "Hyprland"),
        ],
    );
    let mut ui = core.client(Role::Ui);

    let listed = snap(&core.socket(), "startup.entries");
    assert_eq!(listed["entries"][0]["id"], "chat.desktop");
    assert_eq!(listed["entries"][0]["on"], true);
    for (verb, args) in [
        ("startup.set", json!({"id": "chat.desktop", "on": false})),
        ("startup.add", json!({"app": "chat.desktop"})),
        ("startup.remove", json!({"id": "chat.desktop"})),
    ] {
        let refused = ui.call(verb, args).unwrap().unwrap_err();
        assert_eq!(refused.code, "denied", "{verb}");
    }
    assert_eq!(
        fs::read_to_string(autostart.join("chat.desktop")).unwrap(),
        CHAT
    );
    remove_dir_if_present(&root);
}

fn ids(entries: Option<&Value>) -> Vec<String> {
    entries
        .and_then(|entries| entries["entries"].as_array())
        .map(|entries| {
            entries
                .iter()
                .map(|entry| entry["id"].as_str().unwrap().to_string())
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_follower_sees_an_entry_an_app_writes_while_it_watches() {
    let root = env::temp_dir().join(format!("mars-core-startup-live-{}", process::id()));
    remove_dir_if_present(&root);
    let config = root.join("config");
    let config_dirs = root.join("etc");
    fs::create_dir_all(&config).unwrap();
    fs::create_dir_all(&config_dirs).unwrap();
    let core = Core::start_with(
        &["--modules", "startup", "--observe"],
        &[
            ("XDG_CONFIG_HOME", config.to_str().unwrap()),
            ("XDG_CONFIG_DIRS", config_dirs.to_str().unwrap()),
            ("XDG_CURRENT_DESKTOP", "Hyprland"),
        ],
    );
    let mut follower = core.client(Role::Ui);
    follower.sub(&["startup.entries"]).unwrap().unwrap();
    let mut mirror = Mirror::new();
    let first = until(&mut follower, LONG_WAIT, is_published_snap);
    mirror.apply(&first).unwrap();
    assert_eq!(ids(mirror.get("startup.entries")), Vec::<String>::new());

    let autostart = config.join("autostart");
    fs::create_dir_all(&autostart).unwrap();
    fs::write(autostart.join("chat.desktop"), CHAT).unwrap();
    while ids(mirror.get("startup.entries")) != ["chat.desktop"] {
        let msg = until(&mut follower, LONG_WAIT, |_| true);
        mirror.apply(&msg).ok();
    }
    remove_dir_if_present(&root);
}
