use std::path::Path;

use crate::mailbox::CmdError;
use mars_fetch::download::{self, DownloadError};
pub(super) use mars_wallpaper_collections::MAX_PICTURE_BYTES;

pub(super) async fn downloaded(url: &str, into: &Path) -> Result<(), CmdError> {
    download::downloaded(url, into, MAX_PICTURE_BYTES)
        .await
        .map_err(|error| match error {
            DownloadError::TooLarge(_) => {
                CmdError::new("failed", "The picture is over 40 MB".into())
            }
            DownloadError::Offline => CmdError::unavailable("Offline".into()),
            DownloadError::Failed => {
                CmdError::new("failed", "Couldn't download the picture".into())
            }
        })
}
