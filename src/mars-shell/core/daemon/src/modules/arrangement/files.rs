use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process;

use crate::modules::theme::settings_file;
use crate::util::xdg;

const LAYOUT_FILE: &str = "arrangement.toml";
const MONITORS_FILE: &str = "hypr/monitors.lua";

#[must_use]
pub(super) fn layout_path() -> PathBuf {
    settings_file::settings_path().with_file_name(LAYOUT_FILE)
}

#[must_use]
pub(super) fn monitors_path() -> PathBuf {
    xdg::config().join(MONITORS_FILE)
}

fn through_links(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

pub(in crate::modules) fn written_if_changed(path: &Path, text: &str) -> io::Result<bool> {
    let path = through_links(path);
    if fs::read_to_string(&path).is_ok_and(|current| current == text) {
        return Ok(false);
    }
    let folder = path.parent().unwrap_or(Path::new("/"));
    fs::create_dir_all(folder)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temporary = folder.join(format!(".{name}.{}.tmp", process::id()));
    let written = fs::File::create(&temporary).and_then(|mut file| {
        file.write_all(text.as_bytes())?;
        file.sync_all()
    });
    let renamed = written.and_then(|()| fs::rename(&temporary, &path));
    if renamed.is_err()
        && let Err(cleanup) = fs::remove_file(&temporary)
    {
        log::debug!("{}: {cleanup}", temporary.display());
    }
    renamed.map(|()| true)
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn a_linked_file_is_written_where_the_link_points() {
        let folder = env::temp_dir().join(format!("mars-core-arrangement-files-{}", process::id()));
        fs::remove_dir_all(&folder).ok();
        fs::create_dir_all(folder.join("repo")).unwrap();
        fs::write(folder.join("repo/monitors.lua"), "old").unwrap();
        symlink("repo/monitors.lua", folder.join("monitors.lua")).unwrap();
        assert!(written_if_changed(&folder.join("monitors.lua"), "new").unwrap());
        assert!(!written_if_changed(&folder.join("monitors.lua"), "new").unwrap());
        assert!(
            fs::symlink_metadata(folder.join("monitors.lua"))
                .unwrap()
                .is_symlink()
        );
        assert_eq!(
            fs::read_to_string(folder.join("repo/monitors.lua")).unwrap(),
            "new"
        );
        fs::remove_dir_all(&folder).unwrap();
    }
}
