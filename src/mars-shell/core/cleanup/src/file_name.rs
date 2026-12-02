use std::path::{Component, Path, PathBuf};
use std::str::FromStr;

use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileName(PathBuf);

#[derive(Debug, Error)]
#[error("{0:?} isn't the name of one file in the folder")]
pub(crate) struct FileNameError(String);

impl FileName {
    #[must_use]
    pub(crate) fn in_folder(&self, folder: &Path) -> PathBuf {
        folder.join(&self.0)
    }
}

impl FromStr for FileName {
    type Err = FileNameError;

    fn from_str(text: &str) -> Result<FileName, FileNameError> {
        let mut components = Path::new(text).components();
        match (components.next(), components.next()) {
            (Some(Component::Normal(name)), None) => Ok(FileName(PathBuf::from(name))),
            _ => Err(FileNameError(text.to_string())),
        }
    }
}
