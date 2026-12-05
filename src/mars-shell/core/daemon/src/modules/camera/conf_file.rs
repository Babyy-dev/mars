use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::modules::theme::settings_file;
use crate::util::atomic_file::{Link, write_atomically};

const FILE_NAME: &str = "camera.conf";

#[must_use]
pub(super) fn path() -> PathBuf {
    settings_file::settings_path().with_file_name(FILE_NAME)
}

pub(super) fn written_if_changed(path: &Path, text: &str) -> io::Result<()> {
    if fs::read_to_string(path).is_ok_and(|current| current == text) {
        return Ok(());
    }
    write_atomically(path, text.as_bytes(), Link::Replace)
}
