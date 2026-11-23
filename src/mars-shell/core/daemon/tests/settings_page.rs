#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::os::unix::net::UnixDatagram;
use std::path::PathBuf;

use common::{Core, SHORT_WAIT, eventually, snap};
use mars_core_proto::Role;
use serde_json::json;

fn core_with_a_stand_in_window(name: &str) -> (Core, PathBuf) {
    let bin =
        std::env::temp_dir().join(format!("mars-core-settings-{}-{name}", std::process::id()));
    common::remove_dir_if_present(&bin);
    std::fs::create_dir_all(&bin).unwrap();
    common::logging_script(&bin, "mars-ui", "sleep 5");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let core = Core::start_with(&["--modules", "settings"], &[("PATH", path.as_str())]);
    (core, bin)
}

#[test]
fn opening_settings_names_the_page_and_counts_the_opens() {
    let (core, bin) = core_with_a_stand_in_window("open");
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
    let (core, bin) = core_with_a_stand_in_window("front");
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
