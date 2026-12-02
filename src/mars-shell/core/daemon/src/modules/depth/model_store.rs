use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use mars_fetch::download::{self, DownloadError};
use mars_fetch::http::hex;
use rustix::fs::OFlags;
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::task;

use crate::util::remove_if_present;
use crate::util::xdg;

const FOLDER: &str = "mars/models";
const MODEL_FILE: &str = "depth-anything-v2-small-fp32.onnx";
const PART_FILE: &str = "depth-anything-v2-small-fp32.onnx.part";
const UNUSED_SINCE_FILE: &str = "depth-anything-v2-small-fp32.unused-since";
const LOCK_FILE: &str = "depth-anything-v2-small-fp32.lock";
const LOCK_FILE_MODE: u32 = 0o600;
const MODEL_URL: &str = "https://huggingface.co/onnx-community/depth-anything-v2-small/resolve/4472b7362082ad9968fee890ca0f1e5aca36b93d/onnx/model.onnx";
const MODEL_SHA256: &str = "afb6a5c28f3b6bf1618c6e43f02073ef9dfdc70e937502d51603e57b0a1df10c";
const MODEL_BYTES: u64 = 99_060_839;
const LONGEST_DOWNLOAD: Duration = Duration::from_mins(30);
const HASH_CHUNK_BYTES: usize = 1 << 20;

#[derive(Debug, Error)]
pub(super) enum FetchError {
    #[error("{0}")]
    Download(#[from] DownloadError),
    #[error("the download's sha256 is {0}, not the pinned one")]
    Mismatch(String),
    #[error("{0}")]
    File(#[from] io::Error),
    #[error("{0}")]
    Hashing(#[from] task::JoinError),
}

impl FetchError {
    pub(super) fn is_offline(&self) -> bool {
        matches!(self, FetchError::Download(DownloadError::Offline))
    }

    pub(super) fn may_pass(&self) -> bool {
        matches!(
            self,
            FetchError::Download(DownloadError::Offline | DownloadError::Failed)
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OnDisk {
    Present,
    Missing,
}

#[derive(Clone)]
pub(super) struct ModelStore {
    folder: PathBuf,
}

impl ModelStore {
    pub(super) fn in_state_folder() -> ModelStore {
        ModelStore {
            folder: xdg::state().join(FOLDER),
        }
    }

    pub(super) fn model_file(&self) -> PathBuf {
        self.folder.join(MODEL_FILE)
    }

    pub(super) fn has_model(&self) -> bool {
        fs::metadata(self.model_file()).is_ok_and(|model| model.len() == MODEL_BYTES)
    }

    pub(super) async fn noted_unused(&self) -> io::Result<()> {
        let store = self.clone();
        task::spawn_blocking(move || store.note_unused())
            .await
            .map_err(io::Error::other)?
    }

    pub(super) async fn noted_used(&self) -> io::Result<OnDisk> {
        let store = self.clone();
        task::spawn_blocking(move || store.note_used())
            .await
            .map_err(io::Error::other)?
    }

    fn note_unused(&self) -> io::Result<()> {
        let _cleanup_kept_out = self.locked()?;
        remove_if_present(&self.folder.join(PART_FILE))?;
        let unused_since = self.folder.join(UNUSED_SINCE_FILE);
        if unused_since.exists() {
            return Ok(());
        }
        File::create(unused_since).map(drop)
    }

    fn note_used(&self) -> io::Result<OnDisk> {
        let _cleanup_kept_out = self.locked()?;
        remove_if_present(&self.folder.join(UNUSED_SINCE_FILE))?;
        Ok(if self.has_model() {
            OnDisk::Present
        } else {
            OnDisk::Missing
        })
    }

    fn locked(&self) -> io::Result<File> {
        fs::create_dir_all(&self.folder)?;
        let path = self.folder.join(LOCK_FILE);
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .mode(LOCK_FILE_MODE)
            .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits().cast_signed())
            .open(&path)?;
        if !lock.metadata()?.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "{} isn't a plain file, so it can't be a lock",
                    path.display()
                ),
            ));
        }
        lock.lock()?;
        Ok(lock)
    }

    pub(super) async fn fetched(&self) -> Result<(), FetchError> {
        tokio::fs::create_dir_all(&self.folder).await?;
        let part = self.folder.join(PART_FILE);
        download::downloaded_within(MODEL_URL, &part, MODEL_BYTES, LONGEST_DOWNLOAD).await?;
        let hashed = part.clone();
        let sha256 = task::spawn_blocking(move || sha256_on_disk(&hashed)).await??;
        if sha256 != MODEL_SHA256 {
            tokio::fs::remove_file(&part).await?;
            return Err(FetchError::Mismatch(sha256));
        }
        tokio::fs::rename(&part, self.model_file()).await?;
        Ok(())
    }
}

fn sha256_on_disk(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    file.sync_all()?;
    let mut hasher = Sha256::new();
    let mut chunk = vec![0; HASH_CHUNK_BYTES];
    loop {
        let read = file.read(&mut chunk)?;
        if read == 0 {
            return Ok(hex(&hasher.finalize()));
        }
        hasher.update(&chunk[..read]);
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::process;

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let folder = env::temp_dir().join(format!("mars-depth-{}-{name}", process::id()));
        fs::remove_dir_all(&folder).ok();
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn going_unused_keeps_the_first_time_and_drops_a_partial_download() {
        let folder = scratch("unused");
        let store = ModelStore {
            folder: folder.clone(),
        };
        fs::write(folder.join(PART_FILE), "half").unwrap();
        store.note_unused().unwrap();
        let first = fs::metadata(folder.join(UNUSED_SINCE_FILE))
            .unwrap()
            .modified()
            .unwrap();
        store.note_unused().unwrap();
        let second = fs::metadata(folder.join(UNUSED_SINCE_FILE))
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(first, second);
        assert!(!folder.join(PART_FILE).exists());
        assert_eq!(store.note_used().unwrap(), OnDisk::Missing);
        assert!(!folder.join(UNUSED_SINCE_FILE).exists());
        assert!(folder.join(LOCK_FILE).is_file());
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn a_lock_that_is_a_link_is_refused() {
        let folder = scratch("link");
        let store = ModelStore {
            folder: folder.clone(),
        };
        let elsewhere = folder.join("elsewhere");
        fs::write(&elsewhere, "").unwrap();
        fs::write(folder.join(UNUSED_SINCE_FILE), "").unwrap();
        std::os::unix::fs::symlink(&elsewhere, folder.join(LOCK_FILE)).unwrap();
        assert!(store.note_used().is_err());
        assert!(folder.join(UNUSED_SINCE_FILE).exists());
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn a_cut_short_model_is_not_the_model() {
        let folder = scratch("short");
        let store = ModelStore {
            folder: folder.clone(),
        };
        fs::write(folder.join(MODEL_FILE), "").unwrap();
        assert!(!store.has_model());
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn the_hash_reads_the_whole_file() {
        let folder = scratch("hash");
        let file = folder.join("abc");
        fs::write(&file, "abc").unwrap();
        assert_eq!(
            sha256_on_disk(&file).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        fs::remove_dir_all(&folder).ok();
    }
}
