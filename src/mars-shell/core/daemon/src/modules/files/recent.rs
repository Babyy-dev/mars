use std::cmp::Reverse;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};

use super::filter::RowFilter;
use super::listing::{Entry, Readers};
use super::mime::MimeDb;
use super::special::SpecialDirs;
use super::thumbs::ThumbnailCache;
use crate::util::jobs::StopFlag;
use crate::util::xdg;

pub(super) const MOST_RECENTS: usize = 60;
const MOST_FRESH: usize = 6;
const FRESH_FOR: Duration = Duration::from_hours(24);
const MOST_READ_PER_DEVICE_FOLDER: usize = 200;
const MOST_READ_PER_LOCAL_FOLDER: usize = 5_000;
const KEPT_WHILE_SCANNING: usize = 4 * MOST_RECENTS;
const SCANNED_USER_DIRS: &[&str] = &[
    "DESKTOP",
    "DOWNLOAD",
    "DOCUMENTS",
    "PICTURES",
    "VIDEOS",
    "MUSIC",
];
const SCANNED_ONE_LEVEL_DOWN: &[&str] = &["PICTURES", "VIDEOS"];

pub(super) struct DeviceFinds {
    pub found: Vec<Found>,
    pub partial: bool,
}

#[derive(Clone)]
pub(super) struct Found {
    pub folder: PathBuf,
    pub entry: Entry,
}

#[must_use]
pub(crate) fn where_text(folder: &Path) -> String {
    match folder.strip_prefix(xdg::home()) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => folder.to_string_lossy().into_owned(),
    }
}

impl Found {
    #[must_use]
    pub(super) fn row(&self, filter: &RowFilter, mime: &MimeDb) -> Value {
        let mut row = self
            .entry
            .row(&self.folder, filter.matches(&self.entry, mime));
        let path = self
            .folder
            .join(&self.entry.name)
            .to_string_lossy()
            .into_owned();
        row["id"] = json!(path);
        row["where"] = json!(where_text(&self.folder));
        row
    }
}

struct Scan<'parts> {
    readers: Readers<'parts>,
    most_per_folder: usize,
    stop: &'parts StopFlag,
}

impl Scan<'_> {
    fn files_in(
        &self,
        folder: &Path,
        subfolders: Option<&mut Vec<PathBuf>>,
        found: &mut Vec<Found>,
    ) {
        let Ok(listing) = fs::read_dir(folder) else {
            return;
        };
        let mut subfolders = subfolders;
        for item in listing.flatten().take(self.most_per_folder) {
            if self.stop.is_set() {
                return;
            }
            let Ok(name) = item.file_name().into_string() else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let Ok(entry) = self.readers.entry(folder, &name) else {
                continue;
            };
            if entry.is_folder() {
                if let Some(subfolders) = subfolders.as_deref_mut()
                    && !entry.link
                {
                    subfolders.push(folder.join(&name));
                }
                continue;
            }
            found.push(Found {
                folder: folder.to_path_buf(),
                entry,
            });
            if found.len() > KEPT_WHILE_SCANNING {
                keep_newest(found);
            }
        }
    }
}

fn keep_newest(found: &mut Vec<Found>) {
    found.sort_by_key(|found| Reverse(found.entry.modified));
    found.truncate(MOST_RECENTS);
}

fn newest(mut found: Vec<Found>) -> Vec<Found> {
    keep_newest(&mut found);
    found
}

#[must_use]
pub(super) fn newest_local(mime: &MimeDb, stop: &StopFlag) -> Vec<Found> {
    let thumbs = ThumbnailCache::shared();
    let scan = Scan {
        readers: Readers {
            mime,
            thumbs: &thumbs,
        },
        most_per_folder: MOST_READ_PER_LOCAL_FOLDER,
        stop,
    };
    let user_dirs = xdg::user_dirs();
    let home = xdg::home();
    let mut found = Vec::new();
    for dir in user_dirs
        .iter()
        .filter(|dir| SCANNED_USER_DIRS.contains(&dir.key.as_str()) && dir.path != home)
    {
        let mut below = Vec::new();
        let descend = SCANNED_ONE_LEVEL_DOWN.contains(&dir.key.as_str());
        scan.files_in(&dir.path, descend.then_some(&mut below), &mut found);
        for folder in below {
            scan.files_in(&folder, None, &mut found);
        }
    }
    newest(found)
}

#[must_use]
pub(super) fn newest_on_device(device: &Path, mime: &MimeDb, stop: &StopFlag) -> Vec<Found> {
    let thumbs = ThumbnailCache::shared();
    let scan = Scan {
        readers: Readers {
            mime,
            thumbs: &thumbs,
        },
        most_per_folder: MOST_READ_PER_DEVICE_FOLDER,
        stop,
    };
    let mut found = Vec::new();
    let mut below = Vec::new();
    scan.files_in(device, Some(&mut below), &mut found);
    for folder in below {
        scan.files_in(&folder, None, &mut found);
    }
    newest(found)
}

#[must_use]
pub(super) fn rows(
    local: &[Found],
    devices: &[Found],
    partial: bool,
    filter: &RowFilter,
    mime: &MimeDb,
) -> Vec<Value> {
    let all = newest(local.iter().chain(devices).cloned().collect());
    let now = SystemTime::now();
    let special = SpecialDirs::read();
    let mut fresh_left = MOST_FRESH;
    let mut rows: Vec<Value> = all
        .iter()
        .map(|found| {
            let mut row = found.row(filter, mime);
            special.mark(&mut row);
            let recent = now
                .duration_since(found.entry.modified)
                .is_ok_and(|age| age < FRESH_FOR);
            let fresh = fresh_left > 0 && recent && row["matches"] == json!(true);
            if fresh {
                fresh_left -= 1;
            }
            row["fresh"] = json!(fresh);
            row
        })
        .collect();
    if partial {
        rows.push(json!({"id": "", "partial": true}));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::jobs::StopOnDrop;

    #[test]
    fn a_scan_keeps_only_the_newest_while_it_reads() {
        let root = std::env::temp_dir().join(format!("mars-recents-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(&root).unwrap();
        let start = SystemTime::now() - Duration::from_hours(1);
        for at in 0..(KEPT_WHILE_SCANNING * 2) {
            let file = fs::File::create(root.join(format!("f{at}"))).unwrap();
            let seconds = u64::try_from(at).unwrap();
            file.set_modified(start + Duration::from_secs(seconds))
                .unwrap();
        }
        let mime = MimeDb::default();
        let thumbs = ThumbnailCache::shared();
        let stop = StopOnDrop::default();
        let scan = Scan {
            readers: Readers {
                mime: &mime,
                thumbs: &thumbs,
            },
            most_per_folder: MOST_READ_PER_LOCAL_FOLDER,
            stop: &stop.flag(),
        };
        let mut found = Vec::new();
        scan.files_in(&root, None, &mut found);
        assert!(found.len() <= KEPT_WHILE_SCANNING);
        let newest = newest(found);
        assert_eq!(newest.len(), MOST_RECENTS);
        assert_eq!(
            newest[0].entry.name,
            format!("f{}", KEPT_WHILE_SCANNING * 2 - 1)
        );
        fs::remove_dir_all(&root).unwrap();
    }
}
