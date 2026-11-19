use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use super::output::Output;
use super::rules::Lid;

const DRM_FOLDER: &str = "sys/class/drm";
const LID_FOLDER: &str = "proc/acpi/button/lid";
const CARD_PREFIX: &str = "card";
const SHUT_WORD: &str = "closed";

#[must_use]
pub(super) fn system_root() -> PathBuf {
    env::var_os("MARS_SYSROOT")
        .filter(|root| !root.is_empty())
        .map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

#[must_use]
pub(super) fn lid(root: &Path) -> Lid {
    let shut = fs::read_dir(root.join(LID_FOLDER))
        .into_iter()
        .flatten()
        .flatten()
        .next()
        .and_then(|lid| fs::read_to_string(lid.path().join("state")).ok())
        .is_some_and(|state| state.contains(SHUT_WORD));
    if shut { Lid::Shut } else { Lid::Open }
}

#[must_use]
pub(super) fn real_screens(root: &Path, outputs: Vec<Output>) -> Vec<Output> {
    let connectors: Vec<String> = fs::read_dir(root.join(DRM_FOLDER))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.starts_with(CARD_PREFIX))
        .collect();
    outputs
        .into_iter()
        .filter(|output| {
            let suffix = format!("-{}", output.name);
            connectors
                .iter()
                .any(|connector| connector.ends_with(&suffix))
        })
        .collect()
}
