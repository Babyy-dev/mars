use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::io;
use std::io::Read;
use std::io::Seek;
use std::io::Write;
use std::mem;
use std::path::Path;

use rustix::fs::FlockOperation;
use serde_json::Value;

fn changed_under_lock<T>(file: &Path, change: impl FnOnce(&mut Vec<Value>) -> T) -> io::Result<T> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut list = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(file)?;
    rustix::fs::flock(&list, FlockOperation::LockExclusive)?;
    let mut entries = read_entries(&mut list)?;
    let changed = change(&mut entries);
    list.set_len(0)?;
    list.rewind()?;
    list.write_all(Value::Array(entries).to_string().as_bytes())?;
    Ok(changed)
}

fn read_entries(list: &mut File) -> io::Result<Vec<Value>> {
    let mut text = String::new();
    list.read_to_string(&mut text)?;
    match serde_json::from_str(&text) {
        Ok(Value::Array(entries)) => Ok(entries),
        _ => Ok(Vec::new()),
    }
}

pub(super) fn add(file: &Path, entry: Value) -> io::Result<()> {
    changed_under_lock(file, |entries| entries.push(entry))
}

pub(super) fn take(file: &Path, id: &str) -> io::Result<Option<Value>> {
    changed_under_lock(file, |entries| {
        let (taken, kept): (Vec<Value>, Vec<Value>) = mem::take(entries)
            .into_iter()
            .partition(|entry| entry["id"] == id);
        *entries = kept;
        taken.into_iter().next()
    })
}
