use std::ffi::{OsStr, OsString};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use rustix::fs::{AtFlags, Dir, Mode, OFlags, Stat};
use rustix::io::Errno;

pub(super) use crate::util::tree_walk::{file_type, is_folder};

const FOLDER_FLAGS: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::CLOEXEC);

pub(super) struct Folder {
    fd: OwnedFd,
    pub path: PathBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub(super) struct Identity {
    pub device: u64,
    pub inode: u64,
}

impl Identity {
    #[must_use]
    pub(super) fn of(stat: &Stat) -> Identity {
        Identity {
            device: stat.st_dev,
            inode: stat.st_ino,
        }
    }
}

impl Folder {
    pub(super) fn open(path: &Path) -> Result<Folder, Errno> {
        let fd = rustix::fs::open(path, FOLDER_FLAGS, Mode::empty())?;
        Ok(Folder {
            fd,
            path: path.to_path_buf(),
        })
    }

    pub(super) fn holding(entry: &Path) -> Result<(Folder, OsString), Errno> {
        let (Some(parent), Some(name)) = (entry.parent(), entry.file_name()) else {
            return Err(Errno::INVAL);
        };
        Ok((Folder::open(parent)?, name.to_os_string()))
    }

    pub(super) fn child(&self, name: &OsStr) -> Result<Folder, Errno> {
        let fd = rustix::fs::openat(
            &self.fd,
            name,
            FOLDER_FLAGS | OFlags::NOFOLLOW,
            Mode::empty(),
        )?;
        Ok(Folder {
            fd,
            path: self.path.join(name),
        })
    }

    pub(super) fn parent(&self) -> Result<Folder, Errno> {
        let fd = rustix::fs::openat(&self.fd, "..", FOLDER_FLAGS, Mode::empty())?;
        let path = self.path.parent().unwrap_or(&self.path).to_path_buf();
        Ok(Folder { fd, path })
    }

    pub(super) fn stat_of(&self, name: &OsStr) -> Result<Stat, Errno> {
        rustix::fs::statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW)
    }

    pub(super) fn stat(&self) -> Result<Stat, Errno> {
        rustix::fs::fstat(&self.fd)
    }

    pub(super) fn names(&self) -> Result<Vec<OsString>, Errno> {
        let mut names = Vec::new();
        for entry in Dir::read_from(&self.fd)? {
            let name = OsStr::from_bytes(entry?.file_name().to_bytes()).to_os_string();
            if name != "." && name != ".." {
                names.push(name);
            }
        }
        Ok(names)
    }

    #[must_use]
    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    #[must_use]
    pub(super) fn path_of(&self, name: &OsStr) -> PathBuf {
        self.path.join(name)
    }
}

impl AsFd for Folder {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }
}

#[must_use]
pub(super) fn size_of(stat: &Stat) -> u64 {
    u64::try_from(stat.st_size).unwrap_or_default()
}
