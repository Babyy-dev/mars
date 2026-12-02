#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::os::unix::net::UnixDatagram;
use std::path::PathBuf;

use common::{Core, LONG_WAIT, SHORT_WAIT, eventually, snap};
use mars_core_proto::Role;
use serde_json::json;

const STAYS_OPEN: &str = "sleep 5";
const CLOSES_SOON: &str = "sleep 1";

fn core_with_a_stand_in_window(name: &str, window: &str) -> (Core, PathBuf) {
    let bin =
        std::env::temp_dir().join(format!("mars-core-settings-{}-{name}", std::process::id()));
    common::remove_dir_if_present(&bin);
    std::fs::create_dir_all(&bin).unwrap();
    common::logging_script(&bin, "mars-ui", window);
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let core = Core::start_with(&["--modules", "settings"], &[("PATH", path.as_str())]);
    (core, bin)
}

#[test]
fn opening_settings_names_the_page_and_counts_the_opens() {
    let (core, bin) = core_with_a_stand_in_window("open", STAYS_OPEN);
    let mut client = core.client(Role::Ctl);
    client
        .call("settings.open", json!({"page": "activity"}))
        .unwrap()
        .unwrap();
    assert_eq!(
        snap(&core.socket(), "settings.page"),
        json!({"page": "activity", "opens": 1})
    );
    client
        .call("settings.open", json!({"page": "theme"}))
        .unwrap()
        .unwrap();
    assert_eq!(
        snap(&core.socket(), "settings.page"),
        json!({"page": "theme", "opens": 2})
    );
    client.call("settings.open", json!({})).unwrap().unwrap();
    assert_eq!(
        snap(&core.socket(), "settings.page"),
        json!({"page": "", "opens": 3})
    );
    common::remove_dir_if_present(&bin);
}

#[test]
fn the_front_door_forwards_the_settings_page() {
    let (core, bin) = core_with_a_stand_in_window("front", STAYS_OPEN);
    let door = UnixDatagram::unbound().unwrap();
    door.send_to(b"open\0settings\0activity", core.front())
        .unwrap();
    eventually(SHORT_WAIT, || {
        snap(&core.socket(), "settings.page") == json!({"page": "activity", "opens": 1})
    });
    door.send_to(b"open\0settings\0sound", core.front())
        .unwrap();
    eventually(SHORT_WAIT, || {
        snap(&core.socket(), "settings.page") == json!({"page": "sound", "opens": 2})
    });
    door.send_to(b"open\0settings", core.front()).unwrap();
    eventually(SHORT_WAIT, || {
        snap(&core.socket(), "settings.page") == json!({"page": "", "opens": 3})
    });
    common::remove_dir_if_present(&bin);
}

#[test]
fn the_window_state_follows_the_settings_process() {
    let (core, bin) = core_with_a_stand_in_window("window", CLOSES_SOON);
    assert_eq!(
        snap(&core.socket(), "settings.window"),
        json!({"open": false, "generation": 0})
    );
    let mut client = core.client(Role::Ctl);
    client.call("settings.open", json!({})).unwrap().unwrap();
    assert_eq!(
        snap(&core.socket(), "settings.window"),
        json!({"open": true, "generation": 1})
    );
    eventually(LONG_WAIT, || {
        snap(&core.socket(), "settings.window") == json!({"open": false, "generation": 2})
    });
    client.call("settings.open", json!({})).unwrap().unwrap();
    assert_eq!(
        snap(&core.socket(), "settings.window"),
        json!({"open": true, "generation": 3}),
        "a window that ended and a new one never read as the same"
    );
    common::remove_dir_if_present(&bin);
}
