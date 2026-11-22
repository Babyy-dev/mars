use std::path::{Path, PathBuf};
use std::time::SystemTime;

use md5::{Digest, Md5};

use crate::util::file_uri;
use crate::util::http;
use crate::util::xdg;

const SIZES_LARGEST_FIRST: [&str; 2] = ["large", "normal"];

pub(super) struct ThumbnailCache {
    folders: Vec<PathBuf>,
}

impl ThumbnailCache {
    #[must_use]
    pub(super) fn shared() -> ThumbnailCache {
        let root = xdg::user_cache().join("thumbnails");
        ThumbnailCache {
            folders: SIZES_LARGEST_FIRST
                .iter()
                .map(|size| root.join(size))
                .collect(),
        }
    }

    #[must_use]
    pub(super) fn fresh(&self, file: &Path, modified: SystemTime) -> Option<String> {
        let digest = Md5::digest(file_uri::uri_of_path(file).as_bytes());
        let name = format!("{}.png", http::hex(&digest));
        self.folders.iter().find_map(|folder| {
            let thumbnail = folder.join(&name);
            let made = thumbnail.metadata().and_then(|meta| meta.modified()).ok()?;
            (made >= modified).then(|| thumbnail.to_string_lossy().into_owned())
        })
    }
}
