use std::path::{Component, Path, PathBuf};
use std::str::FromStr;

use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RelativeFolder(PathBuf);

#[derive(Debug, Error)]
pub(crate) enum FolderError {
    #[error("folder names no sub-folder of the cache")]
    Empty,
    #[error("folder {0:?} is absolute")]
    Absolute(String),
    #[error("folder {0:?} has a .. in it")]
    Climbs(String),
}

impl RelativeFolder {
    #[must_use]
    pub(crate) fn under(&self, base: &Path) -> PathBuf {
        base.join(&self.0)
    }
}

impl FromStr for RelativeFolder {
    type Err = FolderError;

    fn from_str(text: &str) -> Result<RelativeFolder, FolderError> {
        let mut folder = PathBuf::new();
        for component in Path::new(text).components() {
            match component {
                Component::Normal(name) => folder.push(name),
                Component::CurDir => {}
                Component::ParentDir => return Err(FolderError::Climbs(text.to_string())),
                Component::RootDir | Component::Prefix(_) => {
                    return Err(FolderError::Absolute(text.to_string()));
                }
            }
        }
        if folder.as_os_str().is_empty() {
            return Err(FolderError::Empty);
        }
        Ok(RelativeFolder(folder))
    }
}
