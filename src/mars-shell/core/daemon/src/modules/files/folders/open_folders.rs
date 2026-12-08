use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio::task::JoinSet;
use tokio::time::Instant;

use super::super::Done;
use super::super::folder_helpers::FolderHelpers;
use super::super::left_folders::LeftFolders;
use super::super::mime::MimeDb;
use super::super::places::{self, Mode};
use super::super::shown_rows::ShownRows;
use super::super::watching::Watches;
use super::folder::{Dirty, Folder, Reading};
use super::followed_templates::FollowedTemplates;
use super::publishing::FolderView;
use super::reads::{self, FOLLOW_SETTLES_AFTER, ReadStart};
use crate::modules::fileops::mounts;
use crate::util::heap;
use crate::util::inotify::{Event, Happened};
use crate::util::jobs::StopFlag;

const BIG_VIEW: usize = 2_000;

#[derive(Default)]
pub(in super::super) struct Folders {
    pub(super) watches: Watches,
    pub(super) open: HashMap<PathBuf, Folder>,
    pub(super) views: HashMap<String, FolderView>,
    pub(super) shown: HashMap<String, ShownRows>,
    pub(super) places: HashMap<String, PathBuf>,
    pub(super) sidebars: HashMap<String, Mode>,
    pub(super) templates: Option<FollowedTemplates>,
    pub(super) recent: Vec<PathBuf>,
    pub(super) dirty: HashMap<PathBuf, Dirty>,
    pub(super) flush_at: Option<Instant>,
    pub(super) generations: u64,
    pub(super) helpers: FolderHelpers,
    pub(super) watched_archives: HashMap<PathBuf, PathBuf>,
    pub(super) touched_archives: BTreeMap<PathBuf, Happened>,
    pub(super) last_new_follow: Option<Instant>,
    pub(super) left: LeftFolders,
}

impl Folders {
    #[must_use]
    pub(in super::super) fn is_empty(&self) -> bool {
        self.views.is_empty()
            && self.places.is_empty()
            && self.sidebars.is_empty()
            && self.templates.is_none()
    }

    #[must_use]
    pub(in super::super) fn flush_at(&self) -> Option<Instant> {
        self.flush_at
    }

    pub(in super::super) async fn events(&self) -> io::Result<Vec<Event>> {
        self.watches.events().await
    }

    pub(in super::super) fn open_view(
        &mut self,
        topic: &str,
        view: FolderView,
        jobs: &mut JoinSet<Done>,
        mime: &Arc<MimeDb>,
    ) {
        let path = view.path.clone();
        self.views.insert(topic.to_string(), view);
        self.hold(&path, jobs, mime);
    }

    pub(in super::super) fn open_place(
        &mut self,
        topic: &str,
        path: PathBuf,
        jobs: &mut JoinSet<Done>,
        mime: &Arc<MimeDb>,
    ) {
        self.hold(&path, jobs, mime);
        self.places.insert(topic.to_string(), path);
    }

    pub(in super::super) fn open_sidebar(
        &mut self,
        topic: &str,
        mode: Mode,
        jobs: &mut JoinSet<Done>,
    ) {
        if self.sidebars.is_empty() {
            for folder in places::watched_folders() {
                self.watches.hold(&folder);
            }
        }
        self.sidebars.insert(topic.to_string(), mode);
        reads::read_sidebar(topic, mode, &self.recent, jobs);
    }

    pub(in super::super) fn set_recent_folders(
        &mut self,
        folders: Vec<PathBuf>,
        jobs: &mut JoinSet<Done>,
    ) {
        if self.recent == folders {
            return;
        }
        self.recent = folders;
        for (topic, mode) in &self.sidebars {
            reads::read_sidebar(topic, *mode, &self.recent, jobs);
        }
    }

    pub(in super::super) fn close(&mut self, topic: &str) {
        if let Some(view) = self.views.remove(topic) {
            let shown_rows = self.shown.remove(topic).map_or(0, |shown| shown.len());
            self.release(&view.path);
            if shown_rows >= BIG_VIEW {
                heap::give_back_free_memory();
            }
        } else if let Some(path) = self.places.remove(topic) {
            self.release(&path);
        } else if self.sidebars.remove(topic).is_some() && self.sidebars.is_empty() {
            for folder in places::watched_folders() {
                self.watches.release(&folder);
            }
        }
    }

    fn hold(&mut self, path: &Path, jobs: &mut JoinSet<Done>, mime: &Arc<MimeDb>) {
        if let Some(folder) = self.open.get_mut(path) {
            folder.users += 1;
            return;
        }
        if mounts::stallable_top(path).is_none() {
            self.watches.hold(path);
        }
        let kept = self.left.take(path);
        let facts = kept.as_ref().map(|(_, facts)| *facts).unwrap_or_default();
        self.open.insert(
            path.to_path_buf(),
            Folder {
                users: 1,
                listing: kept.map(|(listing, _)| Ok(listing)),
                facts,
                ..Folder::default()
            },
        );
        let start = self.read_start();
        self.read_whole(path, start, jobs, mime);
    }

    fn read_start(&mut self) -> ReadStart {
        let now = Instant::now();
        let passing = self
            .last_new_follow
            .is_some_and(|last| now.duration_since(last) < FOLLOW_SETTLES_AFTER);
        self.last_new_follow = Some(now);
        if passing {
            ReadStart::AfterSettling
        } else {
            ReadStart::Now
        }
    }

    fn release(&mut self, path: &Path) {
        let Some(folder) = self.open.get_mut(path) else {
            return;
        };
        folder.users -= 1;
        if folder.users > 0 {
            return;
        }
        let left = self.open.remove(path);
        self.dirty.remove(path);
        if mounts::stallable_top(path).is_none() {
            self.watches.release(path);
        }
        if let Some(left) = left
            && let Some(Ok(listing)) = left.listing
            && !left.filling
            && left.archive.is_null()
        {
            self.left.keep(path.to_path_buf(), listing, left.facts);
        }
    }

    #[must_use]
    pub(in super::super) fn forget_left_at(&self) -> Option<Instant> {
        self.left.forget_at()
    }

    pub(in super::super) fn forget_left_before(&mut self, now: Instant) {
        if self.left.forget_left_before(now) > 0 {
            heap::give_back_free_memory();
        }
    }

    pub(super) fn read_whole(
        &mut self,
        path: &Path,
        start: ReadStart,
        jobs: &mut JoinSet<Done>,
        mime: &Arc<MimeDb>,
    ) {
        let Some(folder) = self.open.get_mut(path) else {
            return;
        };
        self.generations += 1;
        folder.generation = self.generations;
        folder.gathering = None;
        let generation = self.generations;
        let path = path.to_path_buf();
        let mime = Arc::clone(mime);
        let stop = StopFlag::default();
        let helped_top = mounts::stallable_top(&path);
        folder.helped = helped_top.is_some();
        let task = if let Some(top) = helped_top {
            let helped = reads::read_helped(self.helpers.clone(), top, path, generation, mime);
            jobs.spawn(reads::settled(start, helped))
        } else {
            let first = reads::read_first_part(path, generation, mime, stop.clone());
            jobs.spawn(reads::settled(start, first))
        };
        folder.reading = Some(Reading { task, stop });
    }

    #[must_use]
    pub(in super::super) fn is_open(&self, path: &Path) -> bool {
        self.open.contains_key(path)
    }

    pub(in super::super) fn live(&self, path: &Path) -> bool {
        self.open.get(path).is_some_and(|folder| !folder.helped) && self.watches.is_live(path)
    }

    #[must_use]
    pub(in super::super) fn is_sidebar(&self, topic: &str) -> bool {
        self.sidebars.contains_key(topic)
    }
}
