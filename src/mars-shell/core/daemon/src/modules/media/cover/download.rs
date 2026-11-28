use std::io;
use std::path::{Path, PathBuf};

use tokio::fs;

use crate::util::http::{DEFAULT_AGENT, HttpErr, Request};

const LARGEST_THUMBNAIL: &str = "/maxresdefault.jpg";
const SMALLER_THUMBNAIL: &str = "/mqdefault.jpg";
const NOT_FOUND: u16 = 404;

#[derive(Debug, thiserror::Error)]
enum CoverError {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("{0}")]
    Http(#[from] HttpErr),
}

async fn fetched(url: &str, into: &Path) -> Result<(), HttpErr> {
    Request::new(url, DEFAULT_AGENT).save(into).await
}

async fn fetched_or_smaller(url: &str, into: &Path) -> Result<(), HttpErr> {
    match fetched(url, into).await {
        Err(HttpErr::Status(NOT_FOUND)) if url.contains(LARGEST_THUMBNAIL) => {
            fetched(&url.replace(LARGEST_THUMBNAIL, SMALLER_THUMBNAIL), into).await
        }
        answer => answer,
    }
}

pub(super) async fn download(url: String, file: PathBuf) {
    let Some(folder) = file.parent() else {
        return;
    };
    let partial = file.with_extension("part");
    let saved = async {
        fs::create_dir_all(folder).await?;
        fetched_or_smaller(&url, &partial).await?;
        fs::rename(&partial, &file).await?;
        Ok::<(), CoverError>(())
    };
    if let Err(e) = saved.await {
        log::info!("media: cover download failed: {e}");
        if let Err(e) = fs::remove_file(&partial).await
            && e.kind() != io::ErrorKind::NotFound
        {
            log::debug!("media: removing {}: {e}", partial.display());
        }
    }
}
