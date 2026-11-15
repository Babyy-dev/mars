use std::env;
use std::path::PathBuf;

#[must_use]
pub(crate) fn home() -> PathBuf {
    PathBuf::from(env::var_os("HOME").unwrap_or_default())
}

#[must_use]
pub(crate) fn dir(variable: &str, under_home: &str) -> PathBuf {
    env::var_os(variable)
        .filter(|dir| !dir.is_empty())
        .map_or_else(|| home().join(under_home), PathBuf::from)
}
