use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use jiff::tz::TimeZone;
use serde_json::{Value, json};

use super::super::files::listing::{self, Entry, Readers};
use super::super::files::mime::MimeDb;
use super::super::files::recent;
use super::super::files::thumbs::ThumbnailCache;
use super::super::files::trash::{self, INFO_SUFFIX};
use super::info::{self, TrashInfo};
use super::roots::Root;

#[derive(Clone, Debug)]
pub(super) struct Item {
    pub trash_name: String,
    pub entry: Entry,
    pub info: Option<TrashInfo>,
    pub device: u64,
    pub inode: u64,
}

#[derive(Default)]
pub(super) struct TrashListing {
    pub trash: Option<PathBuf>,
    pub waited_for: Option<PathBuf>,
    pub items: BTreeMap<String, Item>,
    pub skipped: usize,
    pub truncated: bool,
}

pub(super) struct Reader {
    mime: MimeDb,
    thumbs: ThumbnailCache,
    zone: TimeZone,
}

impl Reader {
    #[must_use]
    pub(super) fn load() -> Reader {
        Reader {
            mime: MimeDb::load(),
            thumbs: ThumbnailCache::shared(),
            zone: TimeZone::system(),
        }
    }

    #[must_use]
    pub(super) fn whole(&self, root: &Root) -> TrashListing {
        let Some(trash) = trash::trash_folder_if_present(&root.place()) else {
            return TrashListing {
                waited_for: root.trash_to_wait_for(),
                ..TrashListing::default()
            };
        };
        let mut listing = TrashListing {
            waited_for: Some(trash.clone()),
            ..TrashListing::default()
        };
        let Ok(found) = fs::read_dir(trash.join("files")) else {
            listing.trash = Some(trash);
            return listing;
        };
        for found in found.flatten() {
            let Ok(name) = found.file_name().into_string() else {
                listing.skipped += 1;
                continue;
            };
            if listing.items.len() == listing::MOST_ROWS {
                listing.truncated = true;
                break;
            }
            if let Some(item) = self.item(&trash, root, &name) {
                listing.items.insert(name, item);
            }
        }
        listing.trash = Some(trash);
        listing
    }

    #[must_use]
    pub(super) fn named(
        &self,
        trash: &Path,
        root: &Root,
        names: &[String],
    ) -> Vec<(String, Option<Item>)> {
        names
            .iter()
            .map(|name| (name.clone(), self.item(trash, root, name)))
            .collect()
    }

    fn item(&self, trash: &Path, root: &Root, name: &str) -> Option<Item> {
        let files = trash.join("files");
        let own = files.join(name).symlink_metadata().ok()?;
        let info_file = trash.join("info").join(format!("{name}{INFO_SUFFIX}"));
        let info = info::read(&info_file, root, &self.zone);
        let shown_name = info
            .as_ref()
            .and_then(|info| info.original.as_deref())
            .and_then(Path::file_name)
            .map_or_else(
                || name.to_string(),
                |shown| shown.to_string_lossy().into_owned(),
            );
        let readers = Readers {
            mime: &self.mime,
            thumbs: &self.thumbs,
        };
        let entry = readers.entry_as(&files, name, &shown_name).ok()?;
        Some(Item {
            trash_name: name.to_string(),
            entry,
            info,
            device: own.dev(),
            inode: own.ino(),
        })
    }
}

impl Item {
    #[must_use]
    pub(super) fn path(&self, trash: &Path) -> PathBuf {
        trash.join("files").join(&self.trash_name)
    }

    #[must_use]
    pub(super) fn row(&self, trash: &Path, root: &Root) -> Value {
        let path = self.path(trash).to_string_lossy().into_owned();
        let original = self.info.as_ref().and_then(|info| info.original.as_deref());
        let deleted = self
            .info
            .as_ref()
            .and_then(|info| info.deleted)
            .map(jiff::Timestamp::as_millisecond);
        let mut row = self.entry.row(&trash.join("files"), true);
        row["id"] = json!(path);
        row["path"] = json!(path);
        row["original"] = json!(original.map(|original| original.to_string_lossy()));
        row["original_folder"] = json!(original.and_then(Path::parent).map(recent::where_text));
        row["deleted"] = json!(deleted);
        row["drive"] = json!(root.drive_label());
        row["orphan"] = json!(self.info.is_none());
        row["trash"] = json!(trash.to_string_lossy());
        row["trash_name"] = json!(self.trash_name);
        row["device"] = json!(self.device);
        row["inode"] = json!(self.inode);
        row
    }
}
