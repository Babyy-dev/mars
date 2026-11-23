use std::path::Path;

use rustix::fs::{CWD, RenameFlags};
use rustix::io::Errno;

#[derive(Debug, thiserror::Error)]
pub(crate) enum MoveError {
    #[error("the name is taken")]
    Taken,
    #[error("this place can't move without risking another file")]
    NoReplaceUnsupported,
    #[error("{0}")]
    Failed(std::io::Error),
}

pub(super) fn moved_without_replacing(from: &Path, to: &Path) -> Result<(), MoveError> {
    match rustix::fs::renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(()),
        Err(Errno::EXIST) => Err(MoveError::Taken),
        Err(Errno::INVAL) if to.starts_with(from) => Err(MoveError::Failed(Errno::INVAL.into())),
        Err(Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP) => Err(MoveError::NoReplaceUnsupported),
        Err(errno) => Err(MoveError::Failed(errno.into())),
    }
}
