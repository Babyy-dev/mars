use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use thiserror::Error;

#[derive(Debug, Error)]
pub(crate) enum LockError {
    #[error("{} isn't a plain file, so it can't be a lock", path.display())]
    NotPlain { path: PathBuf },
    #[error("locking {}: {source}", path.display())]
    Locking { path: PathBuf, source: io::Error },
}

pub(crate) fn lock_unless_busy(path: &Path) -> Result<Option<File>, LockError> {
    let file = open_plain(path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(source)) => Err(locking(path, source)),
    }
}

fn open_plain(path: &Path) -> Result<File, LockError> {
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        created => return created.map_err(|source| locking(path, source)),
    }
    let not_plain = || LockError::NotPlain {
        path: path.to_path_buf(),
    };
    let found = fs::symlink_metadata(path).map_err(|source| locking(path, source))?;
    if !found.is_file() {
        return Err(not_plain());
    }
    let file = File::open(path).map_err(|source| locking(path, source))?;
    let opened = file.metadata().map_err(|source| locking(path, source))?;
    if opened.dev() != found.dev() || opened.ino() != found.ino() {
        return Err(not_plain());
    }
    Ok(file)
}

fn locking(path: &Path, source: io::Error) -> LockError {
    LockError::Locking {
        path: path.to_path_buf(),
        source,
    }
}
