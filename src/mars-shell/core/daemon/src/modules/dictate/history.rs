use std::fs;
use std::fs::OpenOptions;
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use rustix::fs::{FlockOperation, flock};
use serde::Serialize;
use serde_json::Value;

use super::store::{PRIVATE_FILE_MODE, not_utf8, replace_file, utf8_lines};
use crate::util::py;

pub(super) const FILE_NAME: &str = "history.jsonl";
const LOCK_NAME: &str = "history.lock";
const KEPT_SECONDS: f64 = 7.0 * 86400.0;
const SAME_MOMENT_SECONDS: f64 = 0.0005;

#[derive(Clone, Debug, Serialize)]
pub(super) struct Dictation {
    pub t: f64,
    pub text: String,
    pub app: String,
}

fn moment_of(entry: &Value) -> Option<f64> {
    match entry.get("t")? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => py::float(text),
        _ => None,
    }
}

fn parse(line: &str) -> Option<Dictation> {
    let entry: Value = serde_json::from_str(line).ok()?;
    Some(Dictation {
        t: moment_of(&entry)?,
        text: py::stringify(entry.get("text")?),
        app: entry.get("app").map(py::stringify).unwrap_or_default(),
    })
}

fn all(dir: &Path) -> io::Result<Vec<Dictation>> {
    let path = dir.join(FILE_NAME);
    let lines = utf8_lines(&path).ok_or_else(|| not_utf8(&path))?;
    Ok(lines.iter().filter_map(|line| parse(line)).collect())
}

pub(super) fn recent(dir: &Path, now_seconds: f64) -> Vec<Dictation> {
    let cutoff = now_seconds - KEPT_SECONDS;
    let mut recent: Vec<Dictation> = all(dir)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.t >= cutoff)
        .collect();
    recent.sort_by(|a, b| b.t.total_cmp(&a.t));
    recent
}

fn rewrite(dir: &Path, keep: impl Fn(&Dictation) -> bool) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .mode(PRIVATE_FILE_MODE)
        .open(dir.join(LOCK_NAME))?;
    flock(&lock, FlockOperation::LockExclusive)?;
    let mut text = String::new();
    for entry in all(dir)?.into_iter().filter(keep) {
        text.push_str(&serde_json::to_string(&entry).expect("a dictation always serializes"));
        text.push('\n');
    }
    replace_file(&dir.join(FILE_NAME), &text, PRIVATE_FILE_MODE)
}

pub(super) fn forget(dir: &Path, t: f64) -> io::Result<()> {
    rewrite(dir, |entry| (entry.t - t).abs() > SAME_MOMENT_SECONDS)
}

pub(super) fn clear(dir: &Path) -> io::Result<()> {
    rewrite(dir, |_| false)
}
