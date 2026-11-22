use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::util::py;
use crate::util::xdg;

fn path() -> PathBuf {
    xdg::state().join("mars/notifications.json")
}

#[must_use]
pub(super) fn load() -> bool {
    fs::read(path())
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|saved| saved.get("dnd").map(py::truthy))
        .unwrap_or(false)
}

pub(super) fn save(on: bool) {
    let path = path();
    let write = || -> io::Result<()> {
        fs::create_dir_all(path.parent().unwrap_or(Path::new("/")))?;
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, json!({ "dnd": on }).to_string())?;
        fs::rename(&tmp, &path)
    };
    if let Err(error) = write() {
        log::warn!(
            "notify: saving Do Not Disturb to {}: {error}",
            path.display()
        );
    }
}
