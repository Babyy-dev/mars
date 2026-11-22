use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use super::mime::{self, Kind, MimeDb};
use super::thumbs::ThumbnailCache;
use crate::util::ms_since_epoch;

pub(super) const MOST_ROWS: usize = 100_000;
const DECODABLE_IMAGES: &[&str] = &[
    "image/jpeg",
    "image/png",
    "image/webp",
    "image/gif",
    "image/bmp",
];
const LARGEST_DECODABLE_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub name: String,
    pub kind: Kind,
    pub mime: String,
    pub size: Option<u64>,
    pub modified: SystemTime,
    pub link: bool,
    pub broken: bool,
    pub thumb: Option<String>,
}

pub(super) struct Readers<'db> {
    pub mime: &'db MimeDb,
    pub thumbs: &'db ThumbnailCache,
}

impl Readers<'_> {
    pub(super) fn entry(&self, folder: &Path, name: &str) -> io::Result<Entry> {
        let path = folder.join(name);
        let own = path.symlink_metadata()?;
        let link = own.file_type().is_symlink();
        let target = if link {
            path.metadata().ok()
        } else {
            Some(own.clone())
        };
        let broken = target.is_none();
        let shown = target.unwrap_or(own);
        let modified = shown.modified().unwrap_or(UNIX_EPOCH);
        let mime = if broken {
            mime::BROKEN_LINK
        } else if shown.is_dir() {
            mime::FOLDER
        } else {
            self.mime.by_name(name)
        };
        let kind = if broken {
            Kind::Other
        } else {
            self.mime.kind(mime)
        };
        let thumb = kind
            .has_thumbnail()
            .then(|| self.thumbs.fresh(&path, modified))
            .flatten();
        Ok(Entry {
            name: name.to_string(),
            kind,
            mime: mime.to_string(),
            size: (kind != Kind::Folder).then_some(shown.len()),
            modified,
            link,
            broken,
            thumb,
        })
    }

    pub(super) fn folder(&self, folder: &Path) -> io::Result<Listing> {
        let mut listing = Listing::default();
        for found in fs::read_dir(folder)? {
            let Ok(found) = found else {
                continue;
            };
            let Ok(name) = found.file_name().into_string() else {
                listing.skipped += 1;
                continue;
            };
            if listing.entries.len() == MOST_ROWS {
                listing.truncated = true;
                break;
            }
            if let Ok(entry) = self.entry(folder, &name) {
                listing.entries.insert(name, entry);
            }
        }
        Ok(listing)
    }
}

#[derive(Default)]
pub(super) struct Listing {
    pub entries: BTreeMap<String, Entry>,
    pub skipped: usize,
    pub truncated: bool,
}

impl Entry {
    #[must_use]
    pub(super) fn is_hidden(&self) -> bool {
        self.name.starts_with('.')
    }

    #[must_use]
    pub(super) fn is_folder(&self) -> bool {
        self.kind == Kind::Folder
    }

    #[must_use]
    pub(super) fn row(&self, folder: &Path, matches: bool) -> Value {
        let decodable = DECODABLE_IMAGES.contains(&self.mime.as_str())
            && self.size.is_some_and(|size| size < LARGEST_DECODABLE_BYTES);
        json!({
            "id": self.name,
            "name": self.name,
            "path": folder.join(&self.name).to_string_lossy(),
            "kind": self.kind.as_str(),
            "mime": self.mime,
            "size": self.size,
            "modified": ms_since_epoch(self.modified),
            "link": self.link,
            "broken": self.broken,
            "matches": matches,
            "image": decodable,
            "thumb": self.thumb,
        })
    }
}
