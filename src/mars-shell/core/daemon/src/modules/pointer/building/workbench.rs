use std::ffi::OsString;
use std::fs;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use rustix::fs::{CWD, RenameFlags};

use super::build_error::BuildError;

const WORKBENCH_PREFIX: &str = ".";
const WORKBENCH_SUFFIX: &str = "building";
const THEME_FOLDER: &str = "theme";

pub(super) struct Workbench {
    folder: PathBuf,
}

impl Workbench {
    pub(super) fn beside(into: &Path) -> Result<Workbench, BuildError> {
        let parent = into
            .parent()
            .expect("a pointer theme folder lies inside a folder");
        let name = into.file_name().expect("a pointer theme folder has a name");
        let mut folder_name = OsString::from(WORKBENCH_PREFIX);
        folder_name.push(name);
        folder_name.push(format!(".{:08x}.{WORKBENCH_SUFFIX}", fastrand::u32(..)));
        let workbench = Workbench {
            folder: parent.join(folder_name),
        };
        let theme = workbench.theme();
        fs::create_dir_all(&theme).map_err(BuildError::io("creating", &theme))?;
        Ok(workbench)
    }

    #[must_use]
    pub(super) fn folder(&self) -> &Path {
        &self.folder
    }

    #[must_use]
    pub(super) fn theme(&self) -> PathBuf {
        self.folder.join(THEME_FOLDER)
    }

    pub(super) fn swap_into(self, into: &Path) -> Result<(), BuildError> {
        let theme = self.theme();
        synced(&theme).map_err(BuildError::io("saving to disk", &theme))?;
        let placed = if fs::symlink_metadata(into).is_ok() {
            rustix::fs::renameat_with(CWD, &theme, CWD, into, RenameFlags::EXCHANGE)
                .map_err(io::Error::from)
        } else {
            fs::rename(&theme, into)
        };
        placed.map_err(BuildError::io("putting in place", into))
    }
}

impl Drop for Workbench {
    fn drop(&mut self) {
        if let Err(error) = removed_if_present(&self.folder) {
            log::warn!("removing {}: {error}", self.folder.display());
        }
    }
}

fn synced(folder: &Path) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            synced(&entry.path())?;
        } else if kind.is_file() {
            File::open(entry.path())?.sync_all()?;
        }
    }
    File::open(folder)?.sync_all()
}

fn removed_if_present(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}
