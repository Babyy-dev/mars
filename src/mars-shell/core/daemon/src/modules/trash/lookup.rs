use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use jiff::tz::TimeZone;

use super::super::files::trash::{self, INFO_SUFFIX};
use super::info;
use super::roots::{self, Root};

pub(in crate::modules) struct KnownTrash {
    pub path: PathBuf,
    root: Root,
}

impl KnownTrash {
    #[cfg(test)]
    #[must_use]
    pub(in crate::modules) fn on_drive(top: &Path, path: &Path) -> KnownTrash {
        KnownTrash {
            path: path.to_path_buf(),
            root: Root::Drive(top.to_path_buf()),
        }
    }

    #[must_use]
    pub(in crate::modules) fn info_name(trash_name: &OsStr) -> OsString {
        let mut name = trash_name.to_os_string();
        name.push(INFO_SUFFIX);
        name
    }

    #[must_use]
    pub(in crate::modules) fn original_of(&self, trash_name: &OsStr) -> Option<PathBuf> {
        let info_file = self
            .path
            .join("info")
            .join(KnownTrash::info_name(trash_name));
        info::read(&info_file, &self.root, &TimeZone::UTC)?.original
    }
}

fn present(root: Root) -> Option<KnownTrash> {
    let path = trash::trash_folder_if_present(&root.place())?;
    Some(KnownTrash { path, root })
}

#[must_use]
pub(in crate::modules) fn known(path: &Path) -> Option<KnownTrash> {
    if path == trash::home_trash() {
        return present(Root::Home).filter(|known| known.path == path);
    }
    let mounts = trash::mount_table();
    let top = trash::mount_of(&mounts, path)?.top.clone();
    let root = Root::Drive(top);
    if !roots::roots(&mounts, &trash::home_trash()).contains(&root) {
        return None;
    }
    present(root).filter(|known| known.path == path)
}

#[must_use]
pub(in crate::modules) fn every() -> Vec<KnownTrash> {
    roots::roots(&trash::mount_table(), &trash::home_trash())
        .into_iter()
        .filter_map(present)
        .collect()
}
