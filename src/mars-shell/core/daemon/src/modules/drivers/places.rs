use std::env;
use std::path::{Path, PathBuf};

const SYSROOT: &str = "MARS_SYSROOT";
const PACMAN_DB: &str = "MARS_STORE_PACMAN_DB";
const SYSTEM_ROOT: &str = "/";
const SYSTEM_PACMAN_DB: &str = "var/lib/pacman";
const STATE_FOLDER: &str = "var/lib/mars-drivers";

#[derive(Clone, Debug)]
pub(super) struct Places {
    root: PathBuf,
    pacman_db: PathBuf,
}

impl Places {
    #[must_use]
    pub(super) fn from_env() -> Places {
        let root = non_empty_env(SYSROOT).unwrap_or_else(|| PathBuf::from(SYSTEM_ROOT));
        let pacman_db = non_empty_env(PACMAN_DB).unwrap_or_else(|| root.join(SYSTEM_PACMAN_DB));
        Places { root, pacman_db }
    }

    #[cfg(test)]
    #[must_use]
    pub(super) fn under(root: PathBuf) -> Places {
        let pacman_db = root.join(SYSTEM_PACMAN_DB);
        Places { root, pacman_db }
    }

    #[must_use]
    pub(super) fn system(&self, absolute: &str) -> PathBuf {
        self.root.join(absolute.trim_start_matches('/'))
    }

    #[must_use]
    pub(super) fn pacman_db(&self) -> &Path {
        &self.pacman_db
    }

    #[must_use]
    pub(super) fn pacman_local(&self) -> PathBuf {
        self.pacman_db.join("local")
    }

    #[must_use]
    pub(super) fn state_folder(&self) -> PathBuf {
        self.root.join(STATE_FOLDER)
    }
}

fn non_empty_env(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}
