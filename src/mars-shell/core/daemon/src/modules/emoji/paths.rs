use std::env;
use std::path::PathBuf;

fn home() -> PathBuf {
    PathBuf::from(env::var_os("HOME").unwrap_or_default())
}

fn xdg_dir(variable: &str, under_home: &str) -> PathBuf {
    env::var_os(variable)
        .filter(|dir| !dir.is_empty())
        .map_or_else(|| home().join(under_home), PathBuf::from)
}

pub(super) fn data_dir() -> PathBuf {
    home().join(".local/share/mars/data")
}

pub(super) fn state_file() -> PathBuf {
    xdg_dir("XDG_STATE_HOME", ".local/state").join("mars/emoji.json")
}

pub(super) fn kitchen_file() -> PathBuf {
    xdg_dir("XDG_CACHE_HOME", ".cache").join("mars/emoji-kitchen-v2.tsv")
}

pub(super) fn sticker_dir() -> PathBuf {
    kitchen_file().with_file_name("emoji-kitchen")
}
