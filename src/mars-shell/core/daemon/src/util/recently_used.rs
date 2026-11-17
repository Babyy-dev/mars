use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

#[must_use]
pub(crate) fn touched(file: &Path) -> bool {
    fs::File::options()
        .write(true)
        .open(file)
        .and_then(|opened| opened.set_modified(SystemTime::now()))
        .is_ok()
}

pub(crate) fn oldest_kept_after_sweep(folder: &Path, kept_for: Duration) -> Option<Duration> {
    let entries = fs::read_dir(folder).ok()?;
    let mut oldest = None;
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let age = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|modified| SystemTime::now().duration_since(modified).ok())
            .unwrap_or_default();
        if age >= kept_for {
            if let Err(error) = fs::remove_file(&path) {
                log::debug!("{}: {error}", path.display());
            }
            continue;
        }
        oldest = Some(oldest.map_or(age, |known: Duration| known.max(age)));
    }
    oldest
}
