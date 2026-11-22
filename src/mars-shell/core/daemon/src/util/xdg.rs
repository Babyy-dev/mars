use std::env;
use std::path::PathBuf;

use crate::options;

#[must_use]
pub(crate) fn home() -> PathBuf {
    PathBuf::from(env::var_os("HOME").unwrap_or_default())
}

#[must_use]
fn dir(variable: &str, under_home: &str) -> PathBuf {
    env::var_os(variable)
        .filter(|dir| !dir.is_empty())
        .map_or_else(|| home().join(under_home), PathBuf::from)
}

#[must_use]
pub(crate) fn config() -> PathBuf {
    dir("XDG_CONFIG_HOME", ".config")
}

#[must_use]
pub(crate) fn data() -> PathBuf {
    dir("XDG_DATA_HOME", ".local/share")
}

#[must_use]
pub(crate) fn state() -> PathBuf {
    dir("XDG_STATE_HOME", ".local/state")
}

#[must_use]
pub(crate) fn cache() -> PathBuf {
    dir("XDG_CACHE_HOME", ".cache")
}

#[must_use]
pub(crate) fn user_state() -> PathBuf {
    user_dir("XDG_STATE_HOME", ".local/state")
}

#[must_use]
pub(crate) fn user_cache() -> PathBuf {
    user_dir("XDG_CACHE_HOME", ".cache")
}

#[must_use]
pub(crate) fn runtime() -> PathBuf {
    mars_core_proto::paths::runtime_dir()
}

fn user_dir(variable: &str, under_home: &str) -> PathBuf {
    options::user_dir(variable)
        .filter(|dir| !dir.is_empty())
        .map_or_else(|| home().join(under_home), PathBuf::from)
}
