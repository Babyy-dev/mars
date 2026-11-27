use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use super::folders::PlaceFacts;
use super::listing::{Entry, MOST_ROWS, Readers};
use super::mime::MimeDb;
use super::thumbs::ThumbnailCache;
use crate::util::jobs::StopFlag;

const FIRST_PART_ENTRIES: usize = 256;
const LONGEST_PART: Duration = Duration::from_millis(150);
const STAT_THREADS: usize = 4;

pub(super) struct FolderRead {
    folder: PathBuf,
    names: Vec<OsString>,
    stated: usize,
    truncated: bool,
    thumbs: ThumbnailCache,
    stop: StopFlag,
}

pub(super) struct Part {
    pub entries: Vec<(OsString, Entry)>,
    pub facts: Option<PlaceFacts>,
    pub truncated: bool,
    pub rest: Option<FolderRead>,
}

impl FolderRead {
    pub(super) fn start(folder: PathBuf, stop: StopFlag) -> io::Result<FolderRead> {
        let mut names = Vec::new();
        let mut truncated = false;
        for found in fs::read_dir(&folder)? {
            let Ok(found) = found else {
                continue;
            };
            if names.len() == MOST_ROWS {
                truncated = true;
                break;
            }
            names.push(found.file_name());
        }
        Ok(FolderRead {
            folder,
            names,
            stated: 0,
            truncated,
            thumbs: ThumbnailCache::shared_listed_once(),
            stop,
        })
    }

    #[must_use]
    pub(super) fn next_part(mut self, mime: &MimeDb) -> Part {
        let facts = (self.stated == 0).then(|| PlaceFacts::of(&self.folder));
        let most = FIRST_PART_ENTRIES.max(self.stated);
        let end = self.names.len().min(self.stated + most);
        let (claimed, entries) = self.entries_within(&self.names[self.stated..end], mime);
        self.stated += claimed;
        Part {
            entries,
            facts,
            truncated: self.truncated,
            rest: (self.stated < self.names.len()).then_some(self),
        }
    }

    fn entries_within(&self, names: &[OsString], mime: &MimeDb) -> (usize, Vec<(OsString, Entry)>) {
        let readers = Readers {
            mime,
            thumbs: &self.thumbs,
        };
        let ends_at = Instant::now() + LONGEST_PART;
        let next = AtomicUsize::new(0);
        let stat_next = || {
            let mut found = Vec::new();
            while !self.stop.is_set() && Instant::now() < ends_at {
                let Some(name) = names.get(next.fetch_add(1, Ordering::Relaxed)) else {
                    break;
                };
                if let Ok(entry) = readers.entry(&self.folder, name) {
                    found.push((name.clone(), entry));
                }
            }
            found
        };
        let entries = thread::scope(|scope| {
            let workers: Vec<_> = (0..STAT_THREADS.min(names.len()))
                .map(|_| scope.spawn(stat_next))
                .collect();
            workers
                .into_iter()
                .flat_map(|worker| {
                    worker
                        .join()
                        .expect("reading an entry's facts never panics")
                })
                .collect()
        });
        (next.into_inner().min(names.len()), entries)
    }
}
