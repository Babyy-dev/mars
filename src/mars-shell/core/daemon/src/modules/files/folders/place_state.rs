use std::io;
use std::path::Path;

use serde_json::{Value, json};

use super::super::memory::Memory;
use super::super::places;
use super::folder::Folder;
use crate::util::wire_path::wire_path;
use crate::util::xdg;

fn crumbs(path: &Path) -> Vec<Value> {
    let home = xdg::home();
    let (start, start_name) = if path.starts_with(&home) {
        (home.as_path(), "~")
    } else {
        (Path::new("/"), "/")
    };
    let mut crumbs = vec![json!({"name": start_name, "path": wire_path(start)})];
    let mut at = start.to_path_buf();
    for part in path
        .strip_prefix(start)
        .into_iter()
        .flat_map(Path::components)
    {
        at.push(part);
        crumbs.push(json!({"name": part.as_os_str().to_string_lossy(), "path": wire_path(&at)}));
    }
    crumbs
}

pub(super) fn place_state(path: &Path, folder: &Folder, live: bool, memory: &Memory) -> Value {
    let listing = folder.listing.as_ref();
    let name = if path == xdg::home() {
        "Home".to_string()
    } else {
        places::folder_name(path)
    };
    let error = match listing {
        Some(Err(error)) => Some(match error.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => "missing",
            io::ErrorKind::PermissionDenied => "denied",
            _ => "failed",
        }),
        _ => None,
    };
    let read = listing.and_then(|listing| listing.as_ref().ok());
    let path_text = wire_path(path);
    let mut state = folder.facts.wire_fields();
    state.extend([
        ("path".into(), json!(path_text)),
        ("name".into(), json!(name)),
        ("crumbs".into(), json!(crumbs(path))),
        ("live".into(), json!(live)),
        ("view".into(), json!(memory.view(&path_text))),
        ("loading".into(), json!(listing.is_none() || folder.filling)),
        (
            "count".into(),
            json!(read.map_or(0, |listing| listing.entries.len())),
        ),
        (
            "truncated".into(),
            json!(read.is_some_and(|listing| listing.truncated)),
        ),
        ("error".into(), json!(error)),
        ("archive".into(), folder.archive.clone()),
    ]);
    Value::Object(state)
}
