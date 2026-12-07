use std::fs;
use std::path::Path;

use super::output::Output;
use super::rules::Lid;
use crate::util::lid;

const DRM_FOLDER: &str = "sys/class/drm";
const CARD_PREFIX: &str = "card";

#[must_use]
pub(super) fn lid(root: &Path) -> Lid {
    if lid::is_shut(root) {
        Lid::Shut
    } else {
        Lid::Open
    }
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
