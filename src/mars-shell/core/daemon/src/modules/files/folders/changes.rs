use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tokio::task::JoinSet;
use tokio::time::Instant;

use super::super::Done;
use super::super::archive::Shown;
use super::super::bookmarks;
use super::super::listing::{Entry, Listing};
use super::super::mime::MimeDb;
use super::super::places;
use super::super::watching::Change;
use super::folder::{Folder, Reading};
use super::open_folders::Folders;
use super::place_facts::PlaceFacts;
use super::reads::{self, FolderPart, ReadStart};
use crate::modules::fileops::mounts;
use crate::util::inotify::{Event, Happened};
use crate::util::jobs::StopFlag;

const COALESCE: Duration = Duration::from_millis(150);

impl Folders {
    pub(in super::super) fn note_events(&mut self, events: Vec<Event>) {
        for change in self.watches.changes(events) {
            if let Some(name) = &change.name {
                let touched = change.path.join(name);
                if self.watched_archives.contains_key(&touched) {
                    *self
                        .touched_archives
                        .entry(touched)
                        .or_insert(Happened::empty()) |= change.happened;
                }
            }
            self.note_templates_change(&change);
            if self.sidebars_watch(&change) {
                self.dirty.entry(change.path).or_default().whole = true;
                continue;
            }
            if !self.open.contains_key(&change.path) {
                continue;
            }
            let dirty = self.dirty.entry(change.path).or_default();
            match change.name {
                Some(name) => {
                    dirty.names.insert(name);
                }
                None => dirty.whole = true,
            }
        }
        if !self.dirty.is_empty() || !self.touched_archives.is_empty() || self.templates_changed() {
            self.flush_at
                .get_or_insert_with(|| Instant::now() + COALESCE);
        }
    }

    pub(super) fn sidebars_watch(&self, change: &Change) -> bool {
        let watched = !self.sidebars.is_empty() && places::watched_folders().contains(&change.path);
        let bookmarks_folder = change.path == bookmarks::folder();
        watched
            && (!bookmarks_folder
                || change
                    .name
                    .as_deref()
                    .is_none_or(|name| name == bookmarks::FILE_NAME))
    }

    pub(in super::super) fn flush(&mut self, jobs: &mut JoinSet<Done>, mime: &Arc<MimeDb>) {
        self.flush_at = None;
        let mut sidebars_changed = false;
        for (path, dirty) in std::mem::take(&mut self.dirty) {
            sidebars_changed |= places::watched_folders().contains(&path);
            let Some(folder) = self.open.get_mut(&path) else {
                continue;
            };
            if folder.reading.is_some() {
                folder.dirtied_while_reading.merge(dirty);
                continue;
            }
            if dirty.whole || folder.listing.is_none() {
                self.read_whole(&path, ReadStart::Now, jobs, mime);
            } else {
                self.read_names(path, dirty.names, jobs, mime);
            }
        }
        if sidebars_changed {
            for (topic, mode) in &self.sidebars {
                reads::read_sidebar(topic, *mode, &self.recent, jobs);
            }
        }
        self.reread_changed_templates(jobs);
    }

    pub(super) fn read_names(
        &mut self,
        path: PathBuf,
        names: BTreeSet<OsString>,
        jobs: &mut JoinSet<Done>,
        mime: &Arc<MimeDb>,
    ) {
        let Some(folder) = self.open.get_mut(&path) else {
            return;
        };
        let generation = folder.generation;
        let mime = Arc::clone(mime);
        let helped_top = mounts::stallable_top(&path);
        folder.helped = helped_top.is_some();
        let task = match helped_top {
            Some(top) => {
                let helpers = self.helpers.clone();
                jobs.spawn(async move {
                    let names: Vec<OsString> = names.into_iter().collect();
                    let (found, facts) = helpers.read_names(&top, &path, &names).await;
                    reads::built_changes(found, facts, path, generation, mime).await
                })
            }
            None => jobs.spawn(reads::changed_or_lost(path, generation, move |path| {
                reads::local_changes(path, names, generation, &mime)
            })),
        };
        folder.reading = Some(Reading {
            task,
            stop: StopFlag::default(),
        });
    }

    pub(super) fn read_landed(&mut self, path: &Path, generation: u64) -> Option<&mut Folder> {
        let folder = self
            .open
            .get_mut(path)
            .filter(|folder| folder.generation == generation)?;
        folder.reading = None;
        let dirtied = std::mem::take(&mut folder.dirtied_while_reading);
        if !dirtied.is_empty() {
            self.dirty
                .entry(path.to_path_buf())
                .or_default()
                .merge(dirtied);
            self.flush_at = Some(Instant::now());
        }
        self.open.get_mut(path)
    }

    pub(in super::super) fn listed(
        &mut self,
        path: &Path,
        generation: u64,
        listing: io::Result<Listing>,
        facts: PlaceFacts,
    ) -> bool {
        let Some(folder) = self.read_landed(path, generation) else {
            return false;
        };
        folder.filling = false;
        folder.gathering = None;
        folder.replace_listing(listing);
        folder.facts = facts;
        true
    }

    pub(in super::super) fn part_landed(
        &mut self,
        landed: FolderPart,
        jobs: &mut JoinSet<Done>,
        mime: &Arc<MimeDb>,
    ) -> Option<PathBuf> {
        let FolderPart {
            path,
            generation,
            part,
        } = landed;
        let folder = self
            .open
            .get_mut(&path)
            .filter(|folder| folder.generation == generation)?;
        if let Some(facts) = part.facts {
            folder.facts = facts;
        }
        match folder.take_part(part) {
            Some(rest) => {
                let next = reads::read_next_part(path.clone(), generation, rest, Arc::clone(mime));
                if let Some(reading) = &mut folder.reading {
                    reading.task = jobs.spawn(next);
                }
            }
            None => {
                self.read_landed(&path, generation);
            }
        }
        Some(path)
    }

    pub(in super::super) fn names_lost(&mut self, path: &Path, generation: u64) {
        if self.read_landed(path, generation).is_none() {
            return;
        }
        self.dirty.entry(path.to_path_buf()).or_default().whole = true;
        self.flush_at = Some(Instant::now());
    }

    pub(in super::super) fn changed(
        &mut self,
        path: &Path,
        generation: u64,
        entries: Vec<(OsString, Option<Entry>)>,
        facts: PlaceFacts,
    ) -> bool {
        let Some(folder) = self.read_landed(path, generation) else {
            return false;
        };
        folder.facts = facts;
        let Some(Ok(listing)) = folder.listing.as_mut() else {
            return false;
        };
        for (name, entry) in entries {
            folder.touched.insert(name.clone());
            match entry {
                Some(entry) => {
                    listing.entries.insert(name, entry);
                }
                None => {
                    listing.entries.remove(&name);
                }
            }
        }
        true
    }

    pub(in super::super) fn show_archive_folder(
        &mut self,
        path: &Path,
        generation: u64,
        shown: Shown,
    ) -> bool {
        let Some(folder) = self.read_landed(path, generation) else {
            return false;
        };
        folder.archive = shown.place;
        if let Some(listing) = shown.listing {
            folder.facts = PlaceFacts::inside_archive(listing.is_ok());
            folder.replace_listing(listing);
        }
        true
    }

    pub(in super::super) fn watch_archives(&mut self, archives: &[PathBuf]) {
        let gone: Vec<PathBuf> = self
            .watched_archives
            .keys()
            .filter(|archive| !archives.contains(archive))
            .cloned()
            .collect();
        for archive in gone {
            if let Some(parent) = self.watched_archives.remove(&archive) {
                self.watches.release(&parent);
            }
        }
        for archive in archives {
            let Some(parent) = archive.parent().filter(|_| {
                !self.watched_archives.contains_key(archive)
                    && mounts::stallable_top(archive).is_none()
            }) else {
                continue;
            };
            self.watches.hold(parent);
            self.watched_archives
                .insert(archive.clone(), parent.to_path_buf());
        }
    }

    pub(in super::super) fn take_touched_archives(&mut self) -> BTreeMap<PathBuf, Happened> {
        std::mem::take(&mut self.touched_archives)
    }
}
