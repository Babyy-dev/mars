use std::collections::BTreeSet;
use std::ffi::OsString;
use std::future::Future;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio::task::JoinSet;

use super::super::Done;
use super::super::archive;
use super::super::folder_helpers::{FolderHelpers, Read};
use super::super::folder_read::{FolderRead, Part};
use super::super::listing::{Facts, Listing, Readers};
use super::super::mime::MimeDb;
use super::super::places::{self, Mode};
use super::super::thumbs::ThumbnailCache;
use super::place_facts::PlaceFacts;
use crate::util::jobs::StopFlag;

pub(super) const FOLLOW_SETTLES_AFTER: Duration = Duration::from_millis(70);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ReadStart {
    Now,
    AfterSettling,
}

pub(in super::super) struct FolderPart {
    pub path: PathBuf,
    pub generation: u64,
    pub part: Part,
}

pub(super) fn read_sidebar(topic: &str, mode: Mode, recent: &[PathBuf], jobs: &mut JoinSet<Done>) {
    let topic = topic.to_string();
    let recent = recent.to_vec();
    jobs.spawn_blocking(move || Done::Sidebar {
        topic,
        value: places::sidebar(mode, &recent),
    });
}

pub(super) async fn settled(start: ReadStart, read: impl Future<Output = Done>) -> Done {
    if start == ReadStart::AfterSettling {
        tokio::time::sleep(FOLLOW_SETTLES_AFTER).await;
    }
    read.await
}

pub(super) async fn read_helped(
    helpers: FolderHelpers,
    top: PathBuf,
    path: PathBuf,
    generation: u64,
    mime: Arc<MimeDb>,
) -> Done {
    let mut read = helpers.read_folder(&top, &path).await;
    if let Some(inside) = read.inside.take() {
        return Done::InArchive {
            path,
            generation,
            inside,
        };
    }
    built_listing(read, path, generation, mime).await
}

pub(super) async fn read_first_part(
    path: PathBuf,
    generation: u64,
    mime: Arc<MimeDb>,
    stop: StopFlag,
) -> Done {
    listed_or_lost(path, generation, move |path| {
        match FolderRead::start(path.clone(), stop) {
            Ok(read) => Done::Part(FolderPart {
                part: read.next_part(&mime),
                path,
                generation,
            }),
            Err(error) => unlisted(path, generation, error, &mime),
        }
    })
    .await
}

pub(super) async fn read_next_part(
    path: PathBuf,
    generation: u64,
    read: FolderRead,
    mime: Arc<MimeDb>,
) -> Done {
    listed_or_lost(path, generation, move |path| {
        Done::Part(FolderPart {
            part: read.next_part(&mime),
            path,
            generation,
        })
    })
    .await
}

fn unlisted(path: PathBuf, generation: u64, error: io::Error, mime: &MimeDb) -> Done {
    if error.kind() == io::ErrorKind::NotADirectory
        && let Some(inside) = archive::path::split(&path, mime)
    {
        return Done::InArchive {
            path,
            generation,
            inside,
        };
    }
    Done::Listed {
        facts: PlaceFacts::of(&path),
        path,
        generation,
        listing: Err(error),
    }
}

async fn built_listing(read: Read, path: PathBuf, generation: u64, mime: Arc<MimeDb>) -> Done {
    let facts = read.facts;
    listed_or_lost(path, generation, move |path| {
        let thumbs = ThumbnailCache::shared_listed_once();
        let readers = Readers {
            mime: &mime,
            thumbs: &thumbs,
        };
        let listing = read.entries.map(|found| Listing {
            entries: found
                .into_iter()
                .map(|(name, facts)| {
                    let entry =
                        readers.entry_from(&path.join(&name), &name.to_string_lossy(), facts);
                    (name, entry)
                })
                .collect(),
            truncated: read.truncated,
        });
        Done::Listed {
            facts,
            path,
            generation,
            listing,
        }
    })
    .await
}

pub(super) async fn built_changes(
    found: Vec<(OsString, Option<Facts>)>,
    facts: PlaceFacts,
    path: PathBuf,
    generation: u64,
    mime: Arc<MimeDb>,
) -> Done {
    changed_or_lost(path, generation, move |path| {
        let thumbs = ThumbnailCache::shared();
        let readers = Readers {
            mime: &mime,
            thumbs: &thumbs,
        };
        let entries = found
            .into_iter()
            .map(|(name, facts)| {
                let entry = facts.map(|facts| {
                    readers.entry_from(&path.join(&name), &name.to_string_lossy(), facts)
                });
                (name, entry)
            })
            .collect();
        Done::Changed {
            facts,
            path,
            generation,
            entries,
        }
    })
    .await
}

pub(super) fn local_changes(
    path: PathBuf,
    names: BTreeSet<OsString>,
    generation: u64,
    mime: &MimeDb,
) -> Done {
    let thumbs = ThumbnailCache::shared();
    let readers = Readers {
        mime,
        thumbs: &thumbs,
    };
    let entries = names
        .into_iter()
        .map(|name| {
            let entry = readers.entry(&path, &name).ok();
            (name, entry)
        })
        .collect();
    Done::Changed {
        facts: PlaceFacts::of(&path),
        path,
        generation,
        entries,
    }
}

async fn listed_or_lost(
    path: PathBuf,
    generation: u64,
    read: impl FnOnce(PathBuf) -> Done + Send + 'static,
) -> Done {
    read_off_thread(path.clone(), read)
        .await
        .unwrap_or_else(|lost| Done::Listed {
            facts: PlaceFacts::default(),
            path,
            generation,
            listing: Err(lost),
        })
}

pub(in super::super) async fn changed_or_lost(
    path: PathBuf,
    generation: u64,
    read: impl FnOnce(PathBuf) -> Done + Send + 'static,
) -> Done {
    read_off_thread(path.clone(), read)
        .await
        .unwrap_or(Done::NamesLost { path, generation })
}

async fn read_off_thread(
    path: PathBuf,
    read: impl FnOnce(PathBuf) -> Done + Send + 'static,
) -> io::Result<Done> {
    let shown = path.display().to_string();
    tokio::task::spawn_blocking(move || read(path))
        .await
        .map_err(|lost| {
            log::warn!("files: reading {shown} failed: {lost}");
            io::Error::other(lost.to_string())
        })
}
