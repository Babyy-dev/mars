use std::fs;
use std::path::Path;

use mars_core_proto::Role;
use serde_json::json;

use super::Core;

const REMEMBERED: &str = r#"{"charge_limit": 80, "profile": "quiet"}"#;

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).unwrap();
        }
    }
}

pub fn copy_recorded_laptop(sysroot: &Path, state: &Path) {
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sysroot"),
        sysroot,
    );
    fs::create_dir_all(state).unwrap();
    fs::write(state.join("power.json"), REMEMBERED).unwrap();
}

pub fn after_power_caught_up(core: &Core) {
    core.client(Role::Ctl)
        .call("power.cpu_now", json!({}))
        .unwrap()
        .unwrap();
}
