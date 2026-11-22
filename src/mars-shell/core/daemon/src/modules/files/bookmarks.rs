use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::util::file_uri;
use crate::util::xdg;

pub(super) struct Bookmark {
    pub path: PathBuf,
    pub label: Option<String>,
}

#[must_use]
pub(super) fn folder() -> PathBuf {
    xdg::config().join("gtk-3.0")
}

pub(super) const FILE_NAME: &str = "bookmarks";

fn file() -> PathBuf {
    folder().join(FILE_NAME)
}

#[must_use]
pub(super) fn read() -> Vec<Bookmark> {
    let text = fs::read_to_string(file()).unwrap_or_default();
    text.lines().filter_map(bookmark).collect()
}

fn bookmark(line: &str) -> Option<Bookmark> {
    let (uri, label) = match line.split_once(' ') {
        Some((uri, label)) => (uri, Some(label.trim().to_string())),
        None => (line.trim(), None),
    };
    Some(Bookmark {
        path: file_uri::uri_path_buf(uri)?,
        label: label.filter(|label| !label.is_empty()),
    })
}

pub(super) fn pin(path: &Path, label: Option<&str>) -> io::Result<()> {
    let mut lines = lines_without(path)?;
    let uri = file_uri::uri_of_path(path);
    lines.push(match label {
        Some(label) => format!("{uri} {label}"),
        None => uri,
    });
    write(&lines)
}

pub(super) fn unpin(path: &Path) -> io::Result<()> {
    write(&lines_without(path)?)
}

fn lines_without(path: &Path) -> io::Result<Vec<String>> {
    let text = match fs::read_to_string(file()) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    Ok(text
        .lines()
        .filter(|line| bookmark(line).is_none_or(|bookmark| bookmark.path != path))
        .map(str::to_string)
        .collect())
}

fn write(lines: &[String]) -> io::Result<()> {
    fs::create_dir_all(folder())?;
    let partial = folder().join(format!("{FILE_NAME}.partial"));
    let mut text = lines.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    fs::write(&partial, text)?;
    fs::rename(&partial, file())
}
