use std::env;
use std::path::PathBuf;

#[must_use]
pub(crate) fn config() -> Option<PathBuf> {
    dir("XDG_CONFIG_HOME", ".config")
}

#[must_use]
pub(crate) fn cache() -> Option<PathBuf> {
    dir("XDG_CACHE_HOME", ".cache")
}

fn dir(variable: &str, under_home: &str) -> Option<PathBuf> {
    absolute_path_in(variable)
        .or_else(|| absolute_path_in("HOME").map(|home| home.join(under_home)))
}

fn absolute_path_in(variable: &str) -> Option<PathBuf> {
    env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}
