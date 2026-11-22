use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use serde_json::{Value, json};

use super::bookmarks;
use super::moving::{self, MoveError};
use super::naming;
use super::trash::{self, RestoreError, TrashPlace, Trashed};
use crate::args;
use crate::mailbox::CmdError;
use crate::util::xdg;

const MOST_FOLDER_SUGGESTIONS: usize = 6;

fn failed(doing: &str, path: &Path, error: &dyn std::fmt::Display) -> CmdError {
    CmdError::new(
        "failed",
        format!("Couldn't {doing} {}: {error}", path.display()),
    )
}

pub(super) fn absolute(args: &Value, key: &str) -> Result<PathBuf, CmdError> {
    let path = PathBuf::from(args::text(args, key)?);
    if path.is_absolute() {
        Ok(path)
    } else {
        Err(CmdError::bad_request(format!("{key}: an absolute path")))
    }
}

fn entry_itself(path: &Path) -> Option<PathBuf> {
    let entry: PathBuf = path.components().collect();
    matches!(entry.components().next_back(), Some(Component::Normal(_))).then_some(entry)
}

fn entry(args: &Value, key: &str) -> Result<PathBuf, CmdError> {
    entry_itself(&absolute(args, key)?)
        .ok_or_else(|| CmdError::bad_request(format!("{key}: a path that names an entry")))
}

pub(super) fn entries(args: &Value, key: &str) -> Result<Vec<PathBuf>, CmdError> {
    absolute_list(args, key)?
        .iter()
        .map(|path| {
            entry_itself(path)
                .ok_or_else(|| CmdError::bad_request(format!("{key}: paths that name entries")))
        })
        .collect()
}

fn absolute_list(args: &Value, key: &str) -> Result<Vec<PathBuf>, CmdError> {
    let paths: Vec<PathBuf> = args
        .get(key)
        .and_then(Value::as_array)
        .map(|paths| {
            paths
                .iter()
                .filter_map(Value::as_str)
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default();
    if paths.is_empty() || paths.iter().any(|path| !path.is_absolute()) {
        return Err(CmdError::bad_request(format!("{key}: absolute paths")));
    }
    Ok(paths)
}

pub(super) fn check_name(args: &Value) -> Result<Value, CmdError> {
    let folder = absolute(args, "folder")?;
    let name = args::text(args, "name")?;
    let original = args::optional_text(args, "original")?;
    Ok(naming::name_check(&folder, name, original))
}

fn expanded(text: &str) -> Option<PathBuf> {
    match text.strip_prefix('~') {
        Some(rest) => Some(xdg::home().join(rest.trim_start_matches('/'))),
        None => text.starts_with('/').then(|| PathBuf::from(text)),
    }
}

pub(super) fn resolve(args: &Value) -> Result<Value, CmdError> {
    let text = args::text(args, "text")?;
    let Some(asked) = expanded(text) else {
        return Ok(json!({"folder": null, "rest": text, "target": null, "folders": []}));
    };
    let mut folder = if text.ends_with('/') {
        asked.clone()
    } else {
        asked.parent().unwrap_or(&asked).to_path_buf()
    };
    while !folder.is_dir() {
        let Some(parent) = folder.parent() else { break };
        folder = parent.to_path_buf();
    }
    let rest = asked
        .strip_prefix(&folder)
        .map(|rest| rest.to_string_lossy().into_owned())
        .unwrap_or_default();
    let target = exact_match(&folder, &rest, &asked);
    let mut folders = folders_starting_with(&folder, &rest);
    folders.truncate(MOST_FOLDER_SUGGESTIONS);
    Ok(json!({
        "folder": folder.to_string_lossy(),
        "rest": rest,
        "target": target.map(|target| target.to_string_lossy().into_owned()),
        "folders": folders,
    }))
}

fn exact_match(folder: &Path, rest: &str, asked: &Path) -> Option<PathBuf> {
    if asked.symlink_metadata().is_ok() {
        return Some(asked.to_path_buf());
    }
    if rest.is_empty() || rest.contains('/') {
        return None;
    }
    fs::read_dir(folder)
        .ok()?
        .flatten()
        .find(|found| found.file_name().to_string_lossy().to_lowercase() == rest.to_lowercase())
        .map(|found| found.path())
}

fn folders_starting_with(folder: &Path, rest: &str) -> Vec<Value> {
    if rest.contains('/') {
        return Vec::new();
    }
    let start = rest.to_lowercase();
    let Ok(found) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = found
        .flatten()
        .filter(|found| found.path().is_dir())
        .filter_map(|found| found.file_name().into_string().ok())
        .filter(|name| {
            name.to_lowercase().starts_with(&start)
                && (!name.starts_with('.') || rest.starts_with('.'))
        })
        .collect();
    names.sort_by(|a, b| naming::natural_order(a, b));
    names
        .into_iter()
        .map(|name| json!({"path": folder.join(&name).to_string_lossy(), "name": name}))
        .collect()
}

pub(super) fn mkdir(args: &Value) -> Result<Value, CmdError> {
    let folder = absolute(args, "folder")?;
    let made = naming::made_new_folder(&folder)
        .map_err(|error| failed("make a folder in", &folder, &error))?;
    Ok(
        json!({"path": made.to_string_lossy(), "name": made.file_name().map(|name| name.to_string_lossy())}),
    )
}

pub(super) fn rename(args: &Value) -> Result<Value, CmdError> {
    let path = entry(args, "path")?;
    let name = args::text(args, "name")?;
    if let Some(problem) = naming::problem(name) {
        return Err(CmdError::bad_request(format!("name: {}", problem.as_str())));
    }
    let renamed = path.with_file_name(name);
    match moving::moved_without_replacing(&path, &renamed) {
        Ok(()) => Ok(json!({"path": renamed.to_string_lossy()})),
        Err(MoveError::Taken) => Err(CmdError::new("exists", format!("{name} is already here"))),
        Err(MoveError::NoReplaceUnsupported) => Err(CmdError::new(
            "failed",
            "This place can't rename without risking another file".into(),
        )),
        Err(MoveError::Failed(error)) => Err(failed("rename", &path, &error)),
    }
}

pub(super) fn delete(args: &Value) -> Result<Value, CmdError> {
    for path in entries(args, "paths")? {
        let metadata = path
            .symlink_metadata()
            .map_err(|error| failed("delete", &path, &error))?;
        let removed = if metadata.is_dir() {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
        removed.map_err(|error| failed("delete", &path, &error))?;
    }
    Ok(json!({}))
}

pub(super) fn pin(args: &Value) -> Result<Value, CmdError> {
    let path = absolute(args, "path")?;
    let label = args::optional_text(args, "label")?;
    bookmarks::pin(&path, label).map_err(|error| failed("pin", &path, &error))?;
    Ok(json!({}))
}

pub(super) fn unpin(args: &Value) -> Result<Value, CmdError> {
    let path = absolute(args, "path")?;
    bookmarks::unpin(&path).map_err(|error| failed("unpin", &path, &error))?;
    Ok(json!({}))
}

pub(super) struct TrashFailure {
    pub error: CmdError,
    pub moved: Vec<Trashed>,
}

pub(super) fn trash(paths: &[PathBuf]) -> Result<Vec<Trashed>, TrashFailure> {
    let mounts = trash::mount_table();
    let mut planned = Vec::new();
    for path in paths {
        let place = trash::place_for(path, &mounts);
        let usable = match &place {
            TrashPlace::None { why } => Err(io::Error::other(*why)),
            _ if trash::holds_its_trash(path, &place) => {
                Err(io::Error::other("the Trash is inside it"))
            }
            TrashPlace::Home | TrashPlace::Drive { .. } => trash::trash_folder(&place).map(|_| ()),
        };
        if let Err(why) = usable {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy())
                .unwrap_or_default();
            return Err(TrashFailure {
                error: CmdError::new("no_trash", format!("{name} can't go to the Trash: {why}")),
                moved: Vec::new(),
            });
        }
        planned.push((path, place));
    }
    let mut moved = Vec::new();
    for (path, place) in planned {
        match trash::trashed(path, &place) {
            Ok(trashed) => moved.push(trashed),
            Err(error) => {
                return Err(TrashFailure {
                    error: failed("move to the Trash", path, &error),
                    moved,
                });
            }
        }
    }
    Ok(moved)
}

pub(super) struct Untrashed {
    pub restored: Vec<PathBuf>,
    pub left: Vec<Trashed>,
    pub problem: Option<CmdError>,
}

pub(super) fn untrash(items: Vec<Trashed>) -> Untrashed {
    let mut done = Untrashed {
        restored: Vec::new(),
        left: Vec::new(),
        problem: None,
    };
    for item in items {
        let problem = match trash::restored(&item) {
            Ok(()) => {
                done.restored.push(item.original);
                continue;
            }
            Err(RestoreError::Gone) => CmdError::not_found(format!(
                "Couldn't put back {}: {}",
                item.original.display(),
                RestoreError::Gone
            )),
            Err(RestoreError::Move(MoveError::Taken)) => {
                let problem = CmdError::new(
                    "exists",
                    format!(
                        "{} is taken, so it stays in the Trash",
                        item.original.display()
                    ),
                );
                done.left.push(item);
                problem
            }
            Err(error) => {
                let problem = failed("put back", &item.original, &error);
                done.left.push(item);
                problem
            }
        };
        done.problem.get_or_insert(problem);
    }
    done
}
