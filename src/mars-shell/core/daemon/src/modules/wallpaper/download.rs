use std::path::Path;

use crate::mailbox::CmdError;
use crate::util::download::{self, DownloadError};

pub(super) const MAX_PICTURE_BYTES: u64 = 40 * 1024 * 1024;

pub(super) async fn downloaded(url: &str, into: &Path) -> Result<(), CmdError> {
    download::downloaded(url, into, MAX_PICTURE_BYTES)
        .await
        .map_err(|error| match error {
            DownloadError::NotStarted(_) => CmdError::new("failed", error.to_string()),
            DownloadError::TooLarge(_) => {
                CmdError::new("failed", "The picture is over 40 MB".into())
            }
            DownloadError::Offline => CmdError::unavailable("Offline".into()),
            DownloadError::Failed => {
                CmdError::new("failed", "Couldn't download the picture".into())
            }
        })
}
