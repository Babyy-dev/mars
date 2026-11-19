use std::io;
use std::path::{Path, PathBuf};

use thiserror::Error;
use tokio::task::JoinError;

use crate::mailbox::CmdError;
use crate::modules::theme::settings_file::SettingsError;

#[derive(Debug, Error)]
pub(super) enum InstallError {
    #[error("Offline")]
    Offline,
    #[error("Couldn't download {0}")]
    Download(String),
    #[error("{0} isn't a font file")]
    NotFont(String),
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("{0}")]
    Settings(#[from] SettingsError),
    #[error("fc-cache: {0}")]
    CacheNotStarted(io::Error),
    #[error("fc-cache {}: {said}", folder.display())]
    Cache { folder: PathBuf, said: String },
    #[error("installing a font stopped: {0}")]
    Stopped(#[from] JoinError),
}

impl InstallError {
    pub(super) fn io(path: &Path) -> impl FnOnce(io::Error) -> InstallError + '_ {
        move |source| InstallError::Io {
            path: path.to_path_buf(),
            source,
        }
    }
}

impl From<InstallError> for CmdError {
    fn from(error: InstallError) -> CmdError {
        match error {
            InstallError::Offline => CmdError::unavailable(error.to_string()),
            _ => CmdError::new("failed", error.to_string()),
        }
    }
}
