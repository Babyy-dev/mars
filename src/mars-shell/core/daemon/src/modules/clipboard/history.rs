use std::io;

use thiserror::Error;

use super::child;
use super::items;
use super::items::Item;

const PREVIEW_WIDTH: &str = "400";

#[derive(Debug, Error)]
pub(super) enum LoadError {
    #[error(
        "cliphist failed: Command '['cliphist', '-preview-width', '400', 'list']' returned non-zero exit status 1."
    )]
    NonZeroExit,
    #[error("cliphist failed: [Errno 2] No such file or directory: 'cliphist'")]
    NotInstalled,
    #[error("cliphist failed: {0}")]
    Spawn(io::Error),
}

pub(super) async fn load() -> Result<Vec<Item>, LoadError> {
    let mut cliphist = child::command("cliphist");
    cliphist.args(["-preview-width", PREVIEW_WIDTH, "list"]);
    match child::run(cliphist).await {
        Ok(listed) if listed.succeeded => {
            Ok(items::load(&listed.stdout, &items::is_folder_on_disk))
        }
        Ok(_) => Err(LoadError::NonZeroExit),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(LoadError::NotInstalled),
        Err(error) => Err(LoadError::Spawn(error)),
    }
}
