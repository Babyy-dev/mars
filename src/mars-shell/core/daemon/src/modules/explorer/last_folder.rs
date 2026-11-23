use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::util::xdg;

#[must_use]
pub(super) fn file() -> PathBuf {
    xdg::state().join("mars/explorer-folder")
}

#[must_use]
pub(super) fn read(file: &Path) -> Option<String> {
    let text = fs::read_to_string(file).ok()?;
    let folder = text.trim_end_matches('\n');
    (!folder.is_empty()).then(|| folder.to_string())
}

pub(super) fn write(file: &Path, folder: &str) -> io::Result<()> {
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    let partial = file.with_extension("partial");
    fs::write(&partial, format!("{folder}\n"))?;
    fs::rename(&partial, file)
}

#[must_use]
pub(super) fn usable_or_home(last: Option<String>) -> String {
    let home = || xdg::home().to_string_lossy().into_owned();
    match last {
        Some(path) if path.starts_with('/') => {
            if Path::new(&path).is_dir() {
                path
            } else {
                home()
            }
        }
        Some(place) => place,
        None => home(),
    }
}
