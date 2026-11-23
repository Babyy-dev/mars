use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::archive;
use super::mime::{self, Kind, MimeDb};
use super::thumbs::ThumbnailCache;
use crate::util::ms_since_epoch;

pub(crate) const MOST_ROWS: usize = 100_000;
const DECODABLE_IMAGES: &[&str] = &[
    "image/jpeg",
    "image/png",
    "image/webp",
    "image/gif",
    "image/bmp",
];
pub(crate) const LARGEST_PREVIEWED_BYTES: u64 = 64 * 1024 * 1024;

#[must_use]
pub(crate) fn is_decodable_image(mime: &str, size: Option<u64>) -> bool {
    DECODABLE_IMAGES.contains(&mime) && size.is_some_and(|size| size < LARGEST_PREVIEWED_BYTES)
}

#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub name: String,
    pub kind: Kind,
    pub mime: String,
    pub size: Option<u64>,
    pub modified: SystemTime,
    pub link: bool,
    pub broken: bool,
    pub thumb: Option<String>,
    pub contents: Contents,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Contents {
    Archive,
    Text,
    Other,
}

pub(crate) struct Readers<'db> {
    pub mime: &'db MimeDb,
    pub thumbs: &'db ThumbnailCache,
}

impl Readers<'_> {
    pub(super) fn entry(&self, folder: &Path, name: &str) -> io::Result<Entry> {
        self.entry_as(folder, name, name)
    }

    pub(crate) fn entry_as(
        &self,
        folder: &Path,
        name: &str,
        shown_name: &str,
    ) -> io::Result<Entry> {
        let path = folder.join(name);
        Ok(self.entry_from(&path, shown_name, Facts::read(&path)?))
    }

    #[must_use]
    pub(super) fn entry_from(&self, path: &Path, shown_name: &str, facts: Facts) -> Entry {
        let mime = if facts.broken {
            mime::BROKEN_LINK
        } else if facts.folder {
            mime::FOLDER
        } else {
            self.mime.by_name(shown_name)
        };
        let kind = if facts.broken {
            Kind::Other
        } else {
            self.mime.kind(mime)
        };
        let thumb = kind
            .has_thumbnail()
            .then(|| self.thumbs.fresh(path, facts.modified))
            .flatten();
        Entry {
            name: shown_name.to_string(),
            kind,
            mime: mime.to_string(),
            size: (kind != Kind::Folder).then_some(facts.size),
            modified: facts.modified,
            link: facts.link,
            broken: facts.broken,
            thumb,
            contents: if facts.regular
                && !facts.link
                && archive::path::is_browsable_type(self.mime, mime)
            {
                Contents::Archive
            } else if facts.regular && self.mime.is_textual(mime) {
                Contents::Text
            } else {
                Contents::Other
            },
        }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the stat answers a row needs, sent over the helper wire as they are"
)]
pub(super) struct Facts {
    pub link: bool,
    pub broken: bool,
    pub folder: bool,
    pub regular: bool,
    pub size: u64,
    pub modified: SystemTime,
}

impl Facts {
    pub(super) fn read(path: &Path) -> io::Result<Facts> {
        let own = path.symlink_metadata()?;
        let link = own.file_type().is_symlink();
        let target = if link {
            path.metadata().ok()
        } else {
            Some(own.clone())
        };
        let broken = target.is_none();
        let shown = target.unwrap_or(own);
        Ok(Facts {
            link,
            broken,
            folder: shown.is_dir(),
            regular: shown.is_file(),
            size: shown.len(),
            modified: shown.modified().unwrap_or(UNIX_EPOCH),
        })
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
    pub(crate) fn row(&self, folder: &Path, matches: bool) -> Value {
        let decodable = is_decodable_image(&self.mime, self.size);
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
            "browsable": self.contents == Contents::Archive,
            "textual": self.contents == Contents::Text,
        })
    }
}
