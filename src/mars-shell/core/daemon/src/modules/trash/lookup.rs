use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use jiff::tz::TimeZone;

use super::super::files::trash::{self, MountTable};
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

    #[cfg(test)]
    #[must_use]
    pub(in crate::modules) fn at_home(path: &Path) -> KnownTrash {
        KnownTrash {
            path: path.to_path_buf(),
            root: Root::Home,
        }
    }

    #[must_use]
    pub(in crate::modules) fn drive_top(&self) -> Option<&Path> {
        match &self.root {
            Root::Drive(top) | Root::Leftovers(top) => Some(top),
            Root::Home => None,
        }
    }

    #[must_use]
    pub(in crate::modules) fn original_of(&self, trash_name: &OsStr) -> Option<PathBuf> {
        let info_file = self.path.join("info").join(trash::info_name(trash_name));
        info::read(&info_file, &self.root, &TimeZone::UTC)?.original
    }
}

fn present(root: Root) -> Option<KnownTrash> {
    let path = trash::trash_folder_if_present(&root.place())?;
    Some(KnownTrash { path, root })
}

pub(in crate::modules) struct TrashRoot(Root);

impl TrashRoot {
    #[cfg(test)]
    #[must_use]
    pub(in crate::modules) fn drive(top: &Path) -> TrashRoot {
        TrashRoot(Root::Drive(top.to_path_buf()))
    }

    #[cfg(test)]
    #[must_use]
    pub(in crate::modules) fn leftovers(top: &Path) -> TrashRoot {
        TrashRoot(Root::Leftovers(top.to_path_buf()))
    }

    #[must_use]
    pub(in crate::modules) fn takes_nothing_new(&self) -> bool {
        matches!(self.0, Root::Leftovers(_))
    }

    #[must_use]
    pub(in crate::modules) fn shown_path(&self) -> PathBuf {
        self.0
            .top()
            .map_or_else(trash::home_trash, Path::to_path_buf)
    }

    #[must_use]
    pub(in crate::modules) fn found(self) -> Option<KnownTrash> {
        present(self.0)
    }
}

#[must_use]
pub(in crate::modules) fn root_of(table: &MountTable, path: &Path) -> Option<TrashRoot> {
    if path == trash::home_trash() {
        return Some(TrashRoot(Root::Home));
    }
    let top = &table.mount_of(path)?.top;
    roots::roots(table)
        .into_iter()
        .find(|root| root.top() == Some(top))
        .map(TrashRoot)
}

#[must_use]
pub(in crate::modules) fn known(table: &MountTable, path: &Path) -> Option<KnownTrash> {
    root_of(table, path)?
        .found()
        .filter(|known| known.path == path)
}

#[must_use]
pub(in crate::modules) fn in_turn(table: &MountTable) -> Vec<TrashRoot> {
    roots::roots(table).into_iter().map(TrashRoot).collect()
}

#[must_use]
pub(in crate::modules) fn drive_tops(table: &MountTable) -> Vec<PathBuf> {
    roots::roots(table)
        .iter()
        .filter_map(|root| root.top().map(Path::to_path_buf))
        .collect()
}
