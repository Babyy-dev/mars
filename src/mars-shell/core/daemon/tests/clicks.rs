#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fs;

use common::Core;
use mars_core_proto::Role;
use serde_json::json;

const SOUND_THREAD: &str = "clicks";
const SOUND_LIBRARIES: [&str; 3] = ["libasound.so", "libinput.so", "libpipewire"];

fn thread_names(core: &Core) -> Vec<String> {
    fs::read_dir(format!("/proc/{}/task", core.pid()))
        .unwrap()
        .filter_map(|task| fs::read_to_string(task.ok()?.path().join("comm")).ok())
        .map(|name| name.trim().to_string())
        .collect()
}

fn assert_nothing_for_sounds(core: &Core) {
    assert!(!thread_names(core).iter().any(|name| name == SOUND_THREAD));
    let maps = fs::read_to_string(format!("/proc/{}/maps", core.pid())).unwrap();
    for library in SOUND_LIBRARIES {
        assert!(!maps.contains(library), "{library} is loaded");
    }
}

#[test]
fn off_by_default_starts_and_loads_nothing() {
    let core = Core::start(&["--modules", "clicks"]);
    let mut ctl = core.client(Role::Ctl);
    assert_nothing_for_sounds(&core);
    let off = json!({"key": null, "click": null, "volume": 0.7});
    ctl.call("clicks.set", off).unwrap().unwrap();
    assert_nothing_for_sounds(&core);
}

#[test]
fn a_silent_volume_is_off() {
    let core = Core::start(&["--modules", "clicks"]);
    let mut ctl = core.client(Role::Ctl);
    let silent = json!({"key": {"press": ["/nonexistent/key.ogg"]}, "click": null, "volume": 0.0});
    ctl.call("clicks.set", silent).unwrap().unwrap();
    assert_nothing_for_sounds(&core);
}

#[test]
fn an_unreadable_sound_is_refused_and_starts_nothing() {
    let core = Core::start(&["--modules", "clicks"]);
    let mut ctl = core.client(Role::Ctl);
    let missing = json!({
        "key": {"press": ["/nonexistent/key.ogg"], "release": ["/nonexistent/key-up.ogg"]},
        "click": null,
        "volume": 0.5,
    });
    let refused = ctl.call("clicks.set", missing).unwrap().unwrap_err();
    assert_eq!(refused.code, "unavailable");
    assert_nothing_for_sounds(&core);
}

#[test]
fn a_set_without_a_press_or_in_the_old_shape_is_a_bad_request() {
    let core = Core::start(&["--modules", "clicks"]);
    let mut ctl = core.client(Role::Ctl);
    for wrong in [
        json!({"key": {"press": []}, "click": null, "volume": 0.5}),
        json!({"key": null, "click": {"release": ["/a.ogg"]}, "volume": 0.5}),
        json!({"key": "/nonexistent/key.ogg", "click": null, "volume": 0.5}),
    ] {
        let refused = ctl.call("clicks.set", wrong).unwrap().unwrap_err();
        assert_eq!(refused.code, "bad_request");
    }
    assert_nothing_for_sounds(&core);
}

#[test]
fn a_choice_without_a_volume_is_a_bad_request() {
    let core = Core::start(&["--modules", "clicks"]);
    let mut ctl = core.client(Role::Ctl);
    let refused = ctl
        .call("clicks.set", json!({"key": null, "click": null}))
        .unwrap()
        .unwrap_err();
    assert_eq!(refused.code, "bad_request");
}
