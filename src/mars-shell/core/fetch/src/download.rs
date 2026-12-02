use std::path::Path;
use std::time::Duration;

use thiserror::Error;

use super::http::{HttpErr, Request};

const USER_AGENT: &str = "mars-shell/1.0";
const MAX_TIME: Duration = Duration::from_mins(2);
const STALL_TIME: Duration = Duration::from_mins(1);

#[derive(Debug, Error)]
pub enum DownloadError {
    #[error("over {0} bytes")]
    TooLarge(u64),
    #[error("offline")]
    Offline,
    #[error("the download failed")]
    Failed,
}

pub async fn downloaded(url: &str, into: &Path, max_bytes: u64) -> Result<(), DownloadError> {
    downloaded_within(url, into, max_bytes, MAX_TIME).await
}

pub async fn downloaded_within(
    url: &str,
    into: &Path,
    max_bytes: u64,
    max_time: Duration,
) -> Result<(), DownloadError> {
    Request::new(url, USER_AGENT)
        .https_only()
        .within(max_time)
        .given_up_when_stalled_for(STALL_TIME)
        .up_to(max_bytes)
        .save(into)
        .await
        .map_err(|error| {
            log::info!("download {url}: {error}");
            match error {
                HttpErr::TooLarge(limit) => DownloadError::TooLarge(limit),
                HttpErr::Offline(_) => DownloadError::Offline,
                HttpErr::Status(_) | HttpErr::Broken(_) => DownloadError::Failed,
            }
        })
}
