use std::fs;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::util::xdg;

const PRIVATE_DIRECTORY: u32 = 0o700;

static MADE: AtomicU64 = AtomicU64::new(0);

pub(super) struct WorkDir {
    path: PathBuf,
}

impl WorkDir {
    pub(super) fn new(purpose: &str) -> io::Result<WorkDir> {
        let parent = xdg::runtime().join("mars-vpn");
        let mut private = fs::DirBuilder::new();
        private.mode(PRIVATE_DIRECTORY);
        private.recursive(true).create(&parent)?;
        let made = MADE.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!("{purpose}-{}-{made}", process::id()));
        private.recursive(false).create(&path)?;
        Ok(WorkDir { path })
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_dir_all(&self.path) {
            log::warn!("vpn: {} is left behind: {e}", self.path.display());
        }
    }
}
