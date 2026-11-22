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
pub(super) fn load(now_s: u64) -> (bool, Option<u64>) {
    let Some(saved) = fs::read(path())
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
    else {
        return (false, None);
    };
    let on = saved.get("dnd").is_some_and(py::truthy);
    let until = saved.get("until").and_then(Value::as_u64);
    match until {
        Some(until) if on && until <= now_s => (false, None),
        until if on => (true, until),
        _ => (false, None),
    }
}

pub(super) fn save(on: bool, until: Option<u64>) {
    let path = path();
    let write = || -> io::Result<()> {
        fs::create_dir_all(path.parent().unwrap_or(Path::new("/")))?;
        let tmp = path.with_extension("tmp");
        let saved = match until {
            Some(until) if on => json!({ "dnd": on, "until": until }),
            _ => json!({ "dnd": on }),
        };
        fs::write(&tmp, saved.to_string())?;
        fs::rename(&tmp, &path)
    };
    if let Err(error) = write() {
        log::warn!(
            "notify: saving Do Not Disturb to {}: {error}",
            path.display()
        );
    }
}
