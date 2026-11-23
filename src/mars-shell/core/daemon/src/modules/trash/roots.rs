use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use rustix::fs::{Access, FsWord};

use super::super::files::trash::{self, Mount, TrashPlace};

const TMPFS_MAGIC: FsWord = 0x0102_1994;

const NETWORK_FILE_SYSTEMS: &[&str] = &["nfs", "nfs4", "cifs", "smb3", "9p", "afs", "ceph"];
const VIRTUAL_FILE_SYSTEMS: &[&str] = &[
    "proc",
    "sysfs",
    "cgroup2",
    "devpts",
    "devtmpfs",
    "securityfs",
    "debugfs",
    "tracefs",
    "bpf",
    "pstore",
    "efivarfs",
    "mqueue",
    "hugetlbfs",
    "configfs",
    "fusectl",
    "autofs",
    "binfmt_misc",
];

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Root {
    Home,
    Drive(PathBuf),
}

impl Root {
    #[must_use]
    pub(super) fn place(&self) -> TrashPlace {
        match self {
            Root::Home => TrashPlace::Home,
            Root::Drive(top) => TrashPlace::Drive { top: top.clone() },
        }
    }

    #[must_use]
    pub(super) fn top(&self) -> Option<&Path> {
        match self {
            Root::Home => None,
            Root::Drive(top) => Some(top),
        }
    }

    #[must_use]
    pub(super) fn trash_to_wait_for(&self) -> Option<PathBuf> {
        match self {
            Root::Home => Some(trash::home_trash()),
            Root::Drive(top) => worth_waiting_on(top).then(|| trash::own_drive_trash(top)),
        }
    }

    #[must_use]
    pub(super) fn drive_label(&self) -> Option<String> {
        let top = self.top()?;
        Some(top.file_name().map_or_else(
            || top.to_string_lossy().into_owned(),
            |name| name.to_string_lossy().into_owned(),
        ))
    }
}

fn worth_waiting_on(top: &Path) -> bool {
    let user_can_make_one = rustix::fs::access(top, Access::WRITE_OK | Access::EXEC_OK).is_ok();
    user_can_make_one && !in_memory(top)
}

fn in_memory(top: &Path) -> bool {
    rustix::fs::statfs(top).is_ok_and(|found| found.f_type == TMPFS_MAGIC)
}

fn holds_no_trash(file_system: &str) -> bool {
    file_system.starts_with("fuse.")
        || NETWORK_FILE_SYSTEMS.contains(&file_system)
        || VIRTUAL_FILE_SYSTEMS.contains(&file_system)
}

#[must_use]
pub(super) fn roots(mounts: &[Mount], home_trash: &Path) -> BTreeSet<Root> {
    let home_top = trash::mount_of(mounts, home_trash).map(|mount| mount.top.as_path());
    let drives = mounts
        .iter()
        .filter(|mount| !holds_no_trash(&mount.file_system))
        .filter(|mount| Some(mount.top.as_path()) != home_top)
        .map(|mount| Root::Drive(mount.top.clone()));
    std::iter::once(Root::Home).chain(drives).collect()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    const TABLE: &str = "\
22 1 259:2 / / rw,relatime shared:1 - ext4 /dev/nvme0n1p2 rw
23 22 0:21 / /proc rw,nosuid - proc proc rw
24 22 0:30 / /tmp rw,nosuid - tmpfs tmpfs rw
41 22 8:1 / /run/media/me/My\\040Stick rw,nosuid - vfat /dev/sda1 rw
42 22 8:2 / /run/media/me/Win rw,nosuid - fuseblk /dev/sda2 rw
43 22 0:50 / /run/user/1000/gvfs rw,nosuid - fuse.gvfsd-fuse gvfsd-fuse rw
44 22 0:51 / /mnt/share rw - cifs nas:share rw
45 22 0:52 / /mnt/sshfs rw - fuse.sshfs me@host: rw
";

    fn drives(home_trash: &str) -> Vec<String> {
        roots(&trash::mounts(TABLE), Path::new(home_trash))
            .into_iter()
            .map(|root| {
                root.top()
                    .map(|top| top.display().to_string())
                    .unwrap_or_default()
            })
            .collect()
    }

    #[test]
    fn network_fuse_and_virtual_mounts_and_the_home_mount_are_never_roots() {
        assert_eq!(
            drives("/home/me/.local/share/Trash"),
            ["", "/run/media/me/My Stick", "/run/media/me/Win", "/tmp"]
        );
        assert_eq!(
            drives("/tmp/home/.local/share/Trash"),
            ["", "/", "/run/media/me/My Stick", "/run/media/me/Win"]
        );
    }

    struct Top {
        path: PathBuf,
    }

    impl Top {
        fn new(name: &str) -> Top {
            let path = std::env::temp_dir()
                .join(format!("mars-trash-roots-{}-{name}", std::process::id()));
            fs::remove_dir_all(&path).ok();
            fs::create_dir_all(&path).unwrap();
            Top { path }
        }

        fn trash(&self) -> Option<PathBuf> {
            trash::trash_folder_if_present(&Root::Drive(self.path.clone()).place())
        }

        fn listing(&self) -> Vec<PathBuf> {
            let mut found: Vec<PathBuf> = walk(&self.path);
            found.sort();
            found
        }
    }

    impl Drop for Top {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.path).ok();
        }
    }

    fn make_trash(trash: &Path) {
        fs::create_dir_all(trash.join("files")).unwrap();
        fs::create_dir_all(trash.join("info")).unwrap();
    }

    fn walk(folder: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        for entry in fs::read_dir(folder).unwrap().flatten() {
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                found.extend(walk(&path));
            }
            found.push(path);
        }
        found
    }

    fn uid() -> String {
        rustix::process::getuid().as_raw().to_string()
    }

    #[test]
    fn a_sticky_shared_trash_holds_the_users_own_folder() {
        let top = Top::new("sticky");
        let shared = top.path.join(".Trash");
        make_trash(&shared.join(uid()));
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o1777)).unwrap();
        make_trash(&top.path.join(format!(".Trash-{}", uid())));
        assert_eq!(top.trash(), Some(shared.join(uid())));
    }

    #[test]
    fn a_shared_trash_without_the_sticky_bit_falls_back_to_the_users_own() {
        let top = Top::new("plain");
        make_trash(&top.path.join(".Trash").join(uid()));
        let own = top.path.join(format!(".Trash-{}", uid()));
        make_trash(&own);
        assert_eq!(top.trash(), Some(own));
    }

    #[test]
    fn a_symlinked_trash_is_not_a_trash() {
        let top = Top::new("linked");
        let elsewhere = top.path.join("elsewhere");
        make_trash(&elsewhere);
        symlink(&elsewhere, top.path.join(format!(".Trash-{}", uid()))).unwrap();
        assert_eq!(top.trash(), None);
        let own = top.path.join(format!(".Trash-{}", uid()));
        fs::remove_file(&own).unwrap();
        fs::create_dir(&own).unwrap();
        symlink(&elsewhere, own.join("files")).unwrap();
        fs::create_dir(own.join("info")).unwrap();
        assert_eq!(top.trash(), None);
    }

    #[test]
    fn looking_for_a_trash_creates_nothing() {
        let top = Top::new("untouched");
        fs::create_dir(top.path.join(".Trash")).unwrap();
        fs::set_permissions(top.path.join(".Trash"), fs::Permissions::from_mode(0o1777)).unwrap();
        fs::create_dir(top.path.join(format!(".Trash-{}", uid()))).unwrap();
        let before = top.listing();
        assert_eq!(top.trash(), None);
        assert_eq!(top.listing(), before);
    }

    #[test]
    fn a_top_the_user_cannot_write_to_is_never_waited_on() {
        let top = Top::new("locked");
        fs::set_permissions(&top.path, fs::Permissions::from_mode(0o555)).unwrap();
        assert_eq!(Root::Drive(top.path.clone()).trash_to_wait_for(), None);
    }

    #[test]
    fn a_memory_backed_top_is_never_waited_on() {
        assert_eq!(
            Root::Drive(PathBuf::from("/dev/shm")).trash_to_wait_for(),
            None
        );
    }
}
