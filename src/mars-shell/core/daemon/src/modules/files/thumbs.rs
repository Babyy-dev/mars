use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::SystemTime;

use md5::{Digest, Md5};

use crate::util::file_uri;
use crate::util::http;
use crate::util::xdg;

const SIZES_BY_PREFERENCE: [&str; 4] = ["large", "x-large", "xx-large", "normal"];

pub(crate) struct ThumbnailCache {
    folders: Vec<PathBuf>,
    lookup: Lookup,
}

enum Lookup {
    Probing,
    Listed(OnceLock<Vec<HashSet<String>>>),
}

impl ThumbnailCache {
    #[must_use]
    pub(crate) fn shared() -> ThumbnailCache {
        ThumbnailCache::under(&shared_root(), Lookup::Probing)
    }

    #[must_use]
    pub(super) fn shared_listed_once() -> ThumbnailCache {
        ThumbnailCache::under(&shared_root(), Lookup::Listed(OnceLock::new()))
    }

    #[must_use]
    fn under(root: &Path, lookup: Lookup) -> ThumbnailCache {
        ThumbnailCache {
            folders: SIZES_BY_PREFERENCE
                .iter()
                .map(|size| root.join(size))
                .collect(),
            lookup,
        }
    }

    #[must_use]
    pub(super) fn fresh(&self, file: &Path, modified: SystemTime) -> Option<String> {
        let name = thumbnail_name(file);
        self.folders
            .iter()
            .enumerate()
            .filter(|(at, _)| self.may_hold(*at, &name))
            .find_map(|(_, folder)| {
                let thumbnail = folder.join(&name);
                let made = thumbnail.metadata().and_then(|meta| meta.modified()).ok()?;
                (made >= modified).then(|| thumbnail.to_string_lossy().into_owned())
            })
    }

    fn may_hold(&self, folder_at: usize, name: &str) -> bool {
        match &self.lookup {
            Lookup::Probing => true,
            Lookup::Listed(listed) => listed
                .get_or_init(|| {
                    self.folders
                        .iter()
                        .map(PathBuf::as_path)
                        .map(names_in)
                        .collect()
                })
                .get(folder_at)
                .is_some_and(|names| names.contains(name)),
        }
    }
}

fn shared_root() -> PathBuf {
    xdg::user_cache().join("thumbnails")
}

fn names_in(folder: &Path) -> HashSet<String> {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|found| found.ok()?.file_name().into_string().ok())
        .collect()
}

#[must_use]
fn thumbnail_name(file: &Path) -> String {
    let digest = Md5::digest(file_uri::uri_of_path(file).as_bytes());
    format!("{}.png", http::hex(&digest))
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process};

    use super::*;

    #[test]
    fn large_is_preferred_and_newer_sizes_are_found() {
        let root = env::temp_dir().join(format!("mars-thumbs-{}", process::id()));
        let file = root.join("picture.png");
        fs::create_dir_all(&root).unwrap();
        fs::write(&file, b"").unwrap();
        let modified = file.metadata().unwrap().modified().unwrap();
        let name = thumbnail_name(&file);
        let cache = ThumbnailCache::under(&root, Lookup::Probing);
        let found_in =
            |size: &str| Some(root.join(size).join(&name).to_string_lossy().into_owned());

        assert_eq!(cache.fresh(&file, modified), None);
        for size in ["normal", "x-large", "large"] {
            fs::create_dir_all(root.join(size)).unwrap();
            fs::write(root.join(size).join(&name), b"").unwrap();
        }
        assert_eq!(cache.fresh(&file, modified), found_in("large"));
        let listed = ThumbnailCache::under(&root, Lookup::Listed(OnceLock::new()));
        assert_eq!(listed.fresh(&file, modified), found_in("large"));
        fs::remove_file(root.join("large").join(&name)).unwrap();
        assert_eq!(cache.fresh(&file, modified), found_in("x-large"));
        let listed = ThumbnailCache::under(&root, Lookup::Listed(OnceLock::new()));
        assert_eq!(listed.fresh(&file, modified), found_in("x-large"));
        fs::remove_dir_all(&root).unwrap();
    }
}
