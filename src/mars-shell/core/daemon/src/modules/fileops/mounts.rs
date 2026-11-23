use std::fs;
use std::path::{Component, Path, PathBuf};

use super::super::files::trash;

const NETWORK: &[&str] = &["nfs", "nfs4", "cifs", "smb3", "smbfs", "9p", "ceph"];
const REMOVABLE: &[&str] = &[
    "vfat", "msdos", "exfat", "ntfs", "ntfs3", "fuseblk", "iso9660", "udf",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MountKind {
    Local,
    Removable,
    Fuse,
    Gvfs,
    Network,
}

impl MountKind {
    #[must_use]
    pub(super) fn of(path: &Path) -> MountKind {
        let real = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let table = trash::mount_table();
        trash::mount_of(&table, &real).map_or(MountKind::Local, |mount| {
            MountKind::from_file_system(&mount.file_system)
        })
    }

    #[must_use]
    pub(crate) fn from_file_system(file_system: &str) -> MountKind {
        if file_system == trash::GVFS_FILE_SYSTEM {
            MountKind::Gvfs
        } else if REMOVABLE.contains(&file_system) {
            MountKind::Removable
        } else if file_system.starts_with("fuse") {
            MountKind::Fuse
        } else if NETWORK.contains(&file_system) {
            MountKind::Network
        } else {
            MountKind::Local
        }
    }

    #[must_use]
    pub(crate) fn may_stall(self) -> bool {
        matches!(self, MountKind::Fuse | MountKind::Gvfs | MountKind::Network)
    }

    #[must_use]
    pub(super) fn keeps_holes(self) -> bool {
        self == MountKind::Local
    }

    #[must_use]
    pub(super) fn reports_metadata_failures(self) -> bool {
        self == MountKind::Local
    }

    #[must_use]
    pub(super) fn needs_flush(self) -> bool {
        self != MountKind::Local
    }

    #[must_use]
    pub(super) fn may_check_then_rename(self) -> bool {
        self == MountKind::Gvfs
    }

    #[must_use]
    pub(super) fn may_rename_over(self) -> bool {
        matches!(self, MountKind::Gvfs | MountKind::Fuse)
    }
}

#[must_use]
pub(crate) fn stallable_top(path: &Path) -> Option<PathBuf> {
    let table = trash::mount_table();
    let mount = trash::mount_of(&table, &lexically_clean(path))?;
    MountKind::from_file_system(&mount.file_system)
        .may_stall()
        .then(|| mount.top.clone())
}

fn lexically_clean(path: &Path) -> PathBuf {
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                clean.pop();
            }
            Component::CurDir => {}
            other => clean.push(other),
        }
    }
    clean
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_systems_sort_into_the_kinds_that_change_how_files_are_written() {
        assert_eq!(MountKind::from_file_system("ext4"), MountKind::Local);
        assert_eq!(MountKind::from_file_system("tmpfs"), MountKind::Local);
        assert_eq!(MountKind::from_file_system("vfat"), MountKind::Removable);
        assert_eq!(MountKind::from_file_system("fuseblk"), MountKind::Removable);
        assert_eq!(MountKind::from_file_system("fuse.sshfs"), MountKind::Fuse);
        assert_eq!(
            MountKind::from_file_system("fuse.gvfsd-fuse"),
            MountKind::Gvfs
        );
        assert_eq!(MountKind::from_file_system("nfs4"), MountKind::Network);
        assert!(MountKind::Gvfs.may_check_then_rename());
        assert!(!MountKind::Fuse.may_check_then_rename());
    }
}
