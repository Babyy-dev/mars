use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process;

use crate::modules::theme::settings_file;

const FILE_NAME: &str = "camera.conf";

#[must_use]
pub(super) fn path() -> PathBuf {
    settings_file::settings_path().with_file_name(FILE_NAME)
}

pub(super) fn written_if_changed(path: &Path, text: &str) -> io::Result<()> {
    if fs::read_to_string(path).is_ok_and(|current| current == text) {
        return Ok(());
    }
    let folder = path.parent().expect("camera.conf is in a folder");
    fs::create_dir_all(folder)?;
    let temporary = path.with_file_name(format!(".{FILE_NAME}.{}.tmp", process::id()));
    let written = fs::File::create(&temporary).and_then(|mut file| {
        file.write_all(text.as_bytes())?;
        file.sync_all()
    });
    let renamed = written.and_then(|()| fs::rename(&temporary, path));
    if renamed.is_err()
        && let Err(cleanup) = fs::remove_file(&temporary)
    {
        log::debug!("{}: {cleanup}", temporary.display());
    }
    renamed
}
