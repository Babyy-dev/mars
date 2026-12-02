use std::fs;
use std::panic;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use anyhow::Context;
use mars_fetch::http::Http;
use mars_picture::{Picture, Size};
use mars_wallpaper_collections::{BlobSha, MadeAhead, THUMB_HEIGHT, THUMB_WIDTH};

const AT_ONCE: usize = 8;
const PARTIAL_EXTENSION: &str = "partial";
const THUMB_SIZE: Size = Size {
    width: THUMB_WIDTH,
    height: THUMB_HEIGHT,
};

pub(crate) struct WantedThumb {
    pub(crate) blob_sha: BlobSha,
    pub(crate) url: String,
}

#[must_use]
pub(crate) fn thumb_path(blob_sha: &BlobSha) -> PathBuf {
    PathBuf::from(MadeAhead::for_blob(blob_sha.clone()).path())
}

#[must_use]
fn failures_taken<'wanted>(
    out: &Path,
    http: &dyn Http,
    wanted: &'wanted [WantedThumb],
    next: &AtomicUsize,
) -> Vec<&'wanted BlobSha> {
    let mut failed = Vec::new();
    while let Some(picture) = wanted.get(next.fetch_add(1, Ordering::Relaxed)) {
        if let Err(error) = picture.made_in(out, http) {
            log::warn!("{}: {error:#}", picture.url);
            failed.push(&picture.blob_sha);
        }
    }
    failed
}

#[must_use]
pub(crate) fn failures_making<'wanted>(
    out: &Path,
    http: &dyn Http,
    wanted: &'wanted [WantedThumb],
) -> Vec<&'wanted BlobSha> {
    let next_index = AtomicUsize::new(0);
    let next = &next_index;
    thread::scope(|scope| {
        let workers: Vec<_> = (0..AT_ONCE.min(wanted.len()))
            .map(|_| scope.spawn(move || failures_taken(out, http, wanted, next)))
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|payload| panic::resume_unwind(payload))
            })
            .collect()
    })
}

impl WantedThumb {
    fn made_in(&self, out: &Path, http: &dyn Http) -> anyhow::Result<()> {
        let data = http.get(&self.url).context("downloading")?;
        let picture = Picture::decoded(&data).context("decoding")?;
        drop(data);
        let file = out.join(thumb_path(&self.blob_sha));
        let shard = file
            .parent()
            .with_context(|| format!("{} lies in no folder", file.display()))?;
        fs::create_dir_all(shard).with_context(|| format!("creating {}", shard.display()))?;
        let partial = file.with_extension(PARTIAL_EXTENSION);
        let saved = picture
            .covering(THUMB_SIZE)
            .save_jpeg(&partial)
            .context("encoding")
            .and_then(|()| fs::rename(&partial, &file).context("renaming"));
        if saved.is_err() {
            fs::remove_file(&partial).ok();
        }
        saved
    }
}
