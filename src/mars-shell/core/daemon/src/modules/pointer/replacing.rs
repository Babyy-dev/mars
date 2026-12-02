use std::io;
use std::path::{Path, PathBuf};

use thiserror::Error;

const PART_EXTENSION: &str = "part";

#[derive(Debug, Error)]
#[error("{}: {source}", path.display())]
pub(super) struct NotWritten {
    pub path: PathBuf,
    pub source: io::Error,
}

pub(super) async fn replaced(file: &Path, bytes: Vec<u8>) -> Result<(), NotWritten> {
    let not_written = |path: &Path| {
        let path = path.to_path_buf();
        move |source| NotWritten { path, source }
    };
    let folder = file.parent().expect("a written file is in a folder");
    tokio::fs::create_dir_all(folder)
        .await
        .map_err(not_written(folder))?;
    let part = file.with_extension(PART_EXTENSION);
    tokio::fs::write(&part, bytes)
        .await
        .map_err(not_written(&part))?;
    tokio::fs::rename(&part, file)
        .await
        .map_err(not_written(file))
}
