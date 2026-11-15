use std::fs;
use std::io;
use std::path::Path;
use std::process;

use serde::Serialize;
use serde_json::ser::PrettyFormatter;
use serde_json::{Map, Value};

use super::model::Paths;
use crate::util::now_s;

pub(super) type Changes = Vec<(&'static str, Value)>;

fn unreadable_but_there(path: &Path) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    serde_json::from_slice::<Value>(&bytes).is_err()
}

fn as_python_writes_it(state: &Map<String, Value>) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut writer =
        serde_json::Serializer::with_formatter(&mut out, PrettyFormatter::with_indent(b" "));
    state.serialize(&mut writer).map_err(io::Error::other)?;
    Ok(out)
}

pub(super) fn save_state(paths: &Paths, changes: Changes) -> io::Result<Map<String, Value>> {
    let path = paths.state();
    let mut state = match fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
    {
        Some(Value::Object(state)) => state,
        _ => Map::new(),
    };
    if state.is_empty() && unreadable_but_there(&path) {
        let aside = path.with_file_name(format!("vpn.json.unreadable-{}", now_s().floor()));
        fs::rename(&path, aside)?;
    }
    for (key, value) in changes {
        state.insert(key.to_string(), value);
    }
    state.retain(|_, value| !value.is_null());
    fs::create_dir_all(&paths.state_dir)?;
    let temporary = path.with_extension(format!("{}.tmp", process::id()));
    fs::write(&temporary, as_python_writes_it(&state)?)?;
    fs::rename(&temporary, &path)?;
    Ok(state)
}
