use std::collections::HashMap;
use std::fmt;
use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct Identity {
    dev: u64,
    ino: u64,
    size: u64,
    modified_ns: i64,
}

impl Identity {
    #[must_use]
    pub(crate) fn of(meta: &Metadata) -> Identity {
        Identity {
            dev: meta.dev(),
            ino: meta.ino(),
            size: meta.size(),
            modified_ns: meta.mtime() * 1_000_000_000 + meta.mtime_nsec(),
        }
    }

    pub(crate) fn of_file(path: &Path) -> std::io::Result<Identity> {
        std::fs::metadata(path).map(|meta| Identity::of(&meta))
    }

    #[must_use]
    pub(crate) fn size(&self) -> u64 {
        self.size
    }
}

impl fmt::Display for Identity {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            out,
            "{}-{}-{}-{}",
            self.dev, self.ino, self.size, self.modified_ns
        )
    }
}

#[derive(Clone, Default)]
pub(crate) struct Unlocked(Arc<Mutex<HashMap<Identity, String>>>);

impl Unlocked {
    pub(crate) fn keep(&self, archive: Identity, password: &str) {
        self.lock().insert(archive, password.to_string());
    }

    pub(crate) fn forget(&self, archive: Identity) {
        self.lock().remove(&archive);
    }

    #[must_use]
    pub(crate) fn password_of(&self, archive: Identity) -> Option<String> {
        self.lock().get(&archive).cloned()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<Identity, String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
