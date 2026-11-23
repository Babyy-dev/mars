use std::collections::{BTreeSet, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::Instant;

use super::Done;
use super::archive::{self, Shown};
use super::bookmarks;
use super::filter::{FilterName, RowFilter};
use super::helped::{self, FolderHelpers, Read};
use super::listing::{Entry, Facts, Listing, Readers};
use super::memory::Memory;
use super::mime::MimeDb;
use super::order::Order;
use super::places::{self, Mode};
use super::special::SpecialDirs;
use super::thumbs::ThumbnailCache;
use super::trash;
use super::watching::{Change, Watches};
use crate::module::Ctx;
use crate::util::arrivals::{self, Arrival, ArrivalBoard};
use crate::util::inotify::Event;
use crate::util::xdg;

const COALESCE: Duration = Duration::from_millis(150);

pub(super) struct FolderView {
    pub order: Order,
    pub hidden_shown: bool,
    pub filter: FilterName,
    pub path: PathBuf,
}

#[derive(Default)]
struct Folder {
    listing: Option<io::Result<Listing>>,
    facts: PlaceFacts,
    users: usize,
    generation: u64,
    reading: Option<AbortHandle>,
    archive: Value,
}

#[derive(Default)]
struct Dirty {
    names: BTreeSet<String>,
    whole: bool,
}

#[derive(Default)]
pub(super) struct Folders {
    watches: Watches,
    open: HashMap<PathBuf, Folder>,
    views: HashMap<String, FolderView>,
    places: HashMap<String, PathBuf>,
    sidebars: HashMap<String, Mode>,
    recent: Vec<PathBuf>,
    dirty: HashMap<PathBuf, Dirty>,
    flush_at: Option<Instant>,
    generations: u64,
    helpers: FolderHelpers,
    watched_archives: HashMap<PathBuf, PathBuf>,
    touched_archives: BTreeSet<PathBuf>,
}

pub(super) struct Publishing<'parts> {
    pub ctx: &'parts Ctx,
    pub mime: &'parts Arc<MimeDb>,
    pub memory: &'parts Memory,
    pub filter: &'parts dyn Fn(&FilterName) -> RowFilter,
    pub arrivals: &'parts ArrivalBoard,
}

impl Folders {
    #[must_use]
    pub(super) fn is_empty(&self) -> bool {
        self.views.is_empty() && self.places.is_empty() && self.sidebars.is_empty()
    }

    #[must_use]
    pub(super) fn flush_at(&self) -> Option<Instant> {
        self.flush_at
    }

    pub(super) async fn events(&self) -> io::Result<Vec<Event>> {
        self.watches.events().await
    }

    pub(super) fn open_view(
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

    pub(super) fn open_place(
        &mut self,
        topic: &str,
        path: PathBuf,
        jobs: &mut JoinSet<Done>,
        mime: &Arc<MimeDb>,
    ) {
        self.hold(&path, jobs, mime);
        self.places.insert(topic.to_string(), path);
    }

    pub(super) fn open_sidebar(&mut self, topic: &str, mode: Mode, jobs: &mut JoinSet<Done>) {
        if self.sidebars.is_empty() {
            for folder in places::watched_folders() {
                self.watches.hold(&folder);
            }
        }
        self.sidebars.insert(topic.to_string(), mode);
        read_sidebar(topic, mode, &self.recent, jobs);
    }

    pub(super) fn set_recent_folders(&mut self, folders: Vec<PathBuf>, jobs: &mut JoinSet<Done>) {
        if self.recent == folders {
            return;
        }
        self.recent = folders;
        for (topic, mode) in &self.sidebars {
            read_sidebar(topic, *mode, &self.recent, jobs);
        }
    }

    pub(super) fn close(&mut self, topic: &str) {
        if let Some(view) = self.views.remove(topic) {
            self.release(&view.path);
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
        if helped::helped_top(path).is_none() {
            self.watches.hold(path);
        }
        self.open.insert(
            path.to_path_buf(),
            Folder {
                users: 1,
                ..Folder::default()
            },
        );
        self.read_whole(path, jobs, mime);
    }

    fn release(&mut self, path: &Path) {
        let Some(folder) = self.open.get_mut(path) else {
            return;
        };
        folder.users -= 1;
        if folder.users > 0 {
            return;
        }
        if let Some(reading) = self.open.remove(path).and_then(|folder| folder.reading) {
            reading.abort();
        }
        self.dirty.remove(path);
        if helped::helped_top(path).is_none() {
            self.watches.release(path);
        }
    }

    fn read_whole(&mut self, path: &Path, jobs: &mut JoinSet<Done>, mime: &Arc<MimeDb>) {
        let Some(folder) = self.open.get_mut(path) else {
            return;
        };
        self.generations += 1;
        folder.generation = self.generations;
        let generation = self.generations;
        let path = path.to_path_buf();
        let mime = Arc::clone(mime);
        let reading = match helped::helped_top(&path) {
            Some(top) => {
                let helpers = self.helpers.clone();
                jobs.spawn(async move {
                    let mut read = helpers.read_folder(&top, &path).await;
                    if let Some(inside) = read.inside.take() {
                        return Done::InArchive {
                            path,
                            generation,
                            inside,
                        };
                    }
                    built_listing(read, path, generation, mime).await
                })
            }
            None => jobs.spawn_blocking(move || {
                let thumbs = ThumbnailCache::shared();
                let listing = Readers {
                    mime: &mime,
                    thumbs: &thumbs,
                }
                .folder(&path);
                if let Err(error) = &listing
                    && error.kind() == io::ErrorKind::NotADirectory
                    && let Some(inside) = archive::path::split(&path, &mime)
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
                    listing,
                }
            }),
        };
        if let Some(previous) = folder.reading.replace(reading) {
            previous.abort();
        }
    }

    pub(super) fn note_events(&mut self, events: Vec<Event>) {
        for change in self.watches.changes(events) {
            if let Some(name) = &change.name {
                let touched = change.path.join(name);
                if self.watched_archives.contains_key(&touched) {
                    self.touched_archives.insert(touched);
                }
            }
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
        if !self.dirty.is_empty() || !self.touched_archives.is_empty() {
            self.flush_at
                .get_or_insert_with(|| Instant::now() + COALESCE);
        }
    }

    fn sidebars_watch(&self, change: &Change) -> bool {
        let watched = !self.sidebars.is_empty() && places::watched_folders().contains(&change.path);
        let bookmarks_folder = change.path == bookmarks::folder();
        watched
            && (!bookmarks_folder
                || change
                    .name
                    .as_deref()
                    .is_none_or(|name| name == bookmarks::FILE_NAME))
    }

    pub(super) fn flush(&mut self, jobs: &mut JoinSet<Done>, mime: &Arc<MimeDb>) {
        self.flush_at = None;
        let mut sidebars_changed = false;
        for (path, dirty) in std::mem::take(&mut self.dirty) {
            sidebars_changed |= places::watched_folders().contains(&path);
            if !self.open.contains_key(&path) {
                continue;
            }
            let unread = self
                .open
                .get(&path)
                .is_none_or(|folder| folder.listing.is_none());
            if dirty.whole || unread {
                self.read_whole(&path, jobs, mime);
            } else {
                self.read_names(path, dirty.names, jobs, mime);
            }
        }
        if sidebars_changed {
            for (topic, mode) in &self.sidebars {
                read_sidebar(topic, *mode, &self.recent, jobs);
            }
        }
    }

    fn read_names(
        &self,
        path: PathBuf,
        names: BTreeSet<String>,
        jobs: &mut JoinSet<Done>,
        mime: &Arc<MimeDb>,
    ) {
        let Some(folder) = self.open.get(&path) else {
            return;
        };
        let generation = folder.generation;
        let mime = Arc::clone(mime);
        if let Some(top) = helped::helped_top(&path) {
            let helpers = self.helpers.clone();
            jobs.spawn(async move {
                let names: Vec<String> = names.into_iter().collect();
                let (found, facts) = helpers.read_names(&top, &path, &names).await;
                built_changes(found, facts, path, generation, mime).await
            });
            return;
        }
        jobs.spawn_blocking(move || {
            let thumbs = ThumbnailCache::shared();
            let readers = Readers {
                mime: &mime,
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
        });
    }

    pub(super) fn listed(
        &mut self,
        path: &Path,
        generation: u64,
        listing: io::Result<Listing>,
        facts: PlaceFacts,
    ) -> bool {
        let Some(folder) = self
            .open
            .get_mut(path)
            .filter(|folder| folder.generation == generation)
        else {
            return false;
        };
        folder.reading = None;
        folder.listing = Some(listing);
        folder.facts = facts;
        true
    }

    pub(super) fn changed(
        &mut self,
        path: &Path,
        generation: u64,
        entries: Vec<(String, Option<Entry>)>,
        facts: PlaceFacts,
    ) -> bool {
        let Some(folder) = self
            .open
            .get_mut(path)
            .filter(|folder| folder.generation == generation)
        else {
            return false;
        };
        folder.facts = facts;
        let Some(Ok(listing)) = folder.listing.as_mut() else {
            return false;
        };
        for (name, entry) in entries {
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

    #[must_use]
    pub(super) fn is_open(&self, path: &Path) -> bool {
        self.open.contains_key(path)
    }

    pub(super) fn show_archive_folder(
        &mut self,
        path: &Path,
        generation: u64,
        shown: Shown,
    ) -> bool {
        let Some(folder) = self
            .open
            .get_mut(path)
            .filter(|folder| folder.generation == generation)
        else {
            return false;
        };
        folder.reading = None;
        folder.archive = shown.place;
        if let Some(listing) = shown.listing {
            folder.facts = PlaceFacts::inside_archive(listing.is_ok());
            folder.listing = Some(listing);
        }
        true
    }

    pub(super) fn watch_archives(&mut self, archives: &[PathBuf]) {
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
                    && helped::helped_top(archive).is_none()
            }) else {
                continue;
            };
            self.watches.hold(parent);
            self.watched_archives
                .insert(archive.clone(), parent.to_path_buf());
        }
    }

    pub(super) fn take_touched_archives(&mut self) -> BTreeSet<PathBuf> {
        std::mem::take(&mut self.touched_archives)
    }

    pub(super) fn publish_folder(&self, path: &Path, with: &Publishing<'_>) {
        let Some(folder) = self.open.get(path) else {
            return;
        };
        for (topic, view) in self.views.iter().filter(|(_, view)| view.path == path) {
            if let Some(Ok(listing)) = &folder.listing {
                with.ctx.list(topic, view_rows(view, listing, with));
            } else if let Some(Err(_)) = &folder.listing {
                with.ctx.list(topic, Vec::new());
            }
        }
        for (topic, _) in self
            .places
            .iter()
            .filter(|(_, place)| place.as_path() == path)
        {
            with.ctx
                .state(topic, place_state(path, folder, with.memory));
        }
    }

    pub(super) fn publish_all(&self, with: &Publishing<'_>) {
        for path in self.open.keys() {
            self.publish_folder(path, with);
        }
    }

    #[must_use]
    pub(super) fn is_sidebar(&self, topic: &str) -> bool {
        self.sidebars.contains_key(topic)
    }
}

fn read_sidebar(topic: &str, mode: Mode, recent: &[PathBuf], jobs: &mut JoinSet<Done>) {
    let topic = topic.to_string();
    let recent = recent.to_vec();
    jobs.spawn_blocking(move || Done::Sidebar {
        topic,
        value: places::sidebar(mode, &recent),
    });
}

fn view_rows(view: &FolderView, listing: &Listing, with: &Publishing<'_>) -> Vec<Value> {
    let filter = (with.filter)(&view.filter);
    let arrivals = with.arrivals.in_folder(&view.path);
    let mut arriving = Vec::new();
    let mut shown: Vec<&Entry> = Vec::new();
    for entry in listing.entries.values() {
        match arriving_entry(entry, &arrivals, with.mime) {
            Some(renamed) => arriving.push(renamed),
            None if view.hidden_shown || !entry.is_hidden() => shown.push(entry),
            None => {}
        }
    }
    shown.extend(arriving.iter());
    let special = SpecialDirs::read();
    special.sort(&view.path, view.order, &mut shown);
    shown
        .into_iter()
        .map(|entry| {
            let mut row = entry.row(&view.path, filter.matches(entry, with.mime));
            let renamed = arriving.iter().any(|arrived| std::ptr::eq(arrived, entry));
            row["arriving"] = arrival_field(entry, &arrivals, renamed);
            special.mark(&mut row);
            row
        })
        .collect()
}

fn arriving_entry(entry: &Entry, arrivals: &[Arrival], mime: &MimeDb) -> Option<Entry> {
    let (name, job) = arrivals::arriving_name(&entry.name)?;
    let arrival = arrivals
        .iter()
        .find(|arrival| !arrival.merging && arrival.name == name && arrival.job == job)?;
    let mut renamed = entry.clone();
    renamed.name = name.to_string();
    if !entry.is_folder() {
        let shown_mime = mime.by_name(name);
        renamed.kind = mime.kind(shown_mime);
        renamed.mime = shown_mime.to_string();
        renamed.size = Some(arrival.total);
        renamed.thumb = None;
    }
    Some(renamed)
}

fn arrival_field(entry: &Entry, arrivals: &[Arrival], renamed: bool) -> Value {
    arrivals
        .iter()
        .find(|arrival| {
            arrival.name == entry.name
                && arrival.merging != renamed
                && (renamed || entry.is_folder())
        })
        .map_or(
            Value::Null,
            |arrival| json!({"job": arrival.job, "fraction": arrival.fraction}),
        )
}

fn crumbs(path: &Path) -> Vec<Value> {
    let home = xdg::home();
    let (start, start_name) = if path.starts_with(&home) {
        (home.as_path(), "~")
    } else {
        (Path::new("/"), "/")
    };
    let mut crumbs = vec![json!({"name": start_name, "path": start.to_string_lossy()})];
    let mut at = start.to_path_buf();
    for part in path
        .strip_prefix(start)
        .into_iter()
        .flat_map(Path::components)
    {
        at.push(part);
        crumbs.push(
            json!({"name": part.as_os_str().to_string_lossy(), "path": at.to_string_lossy()}),
        );
    }
    crumbs
}

fn access(path: &Path, wanted: rustix::fs::Access) -> bool {
    rustix::fs::access(path, wanted).is_ok()
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PlaceFacts {
    exists: bool,
    readable: bool,
    writable: bool,
    trash: &'static str,
    space: Option<Space>,
}

#[derive(Clone, Copy, Debug)]
struct Space {
    free: u64,
    total: u64,
}

impl Space {
    fn of(path: &Path) -> Option<Space> {
        let stats = rustix::fs::statvfs(path).ok()?;
        Some(Space {
            free: stats.f_bavail.checked_mul(stats.f_frsize)?,
            total: stats.f_blocks.checked_mul(stats.f_frsize)?,
        })
    }
}

impl Default for PlaceFacts {
    fn default() -> PlaceFacts {
        PlaceFacts {
            exists: false,
            readable: false,
            writable: false,
            trash: trash::TrashPlace::None { why: "" }.as_str(),
            space: None,
        }
    }
}

impl PlaceFacts {
    #[must_use]
    pub(super) fn to_wire(self) -> Value {
        json!({
            "exists": self.exists,
            "readable": self.readable,
            "writable": self.writable,
            "trash": self.trash,
            "free": self.space.map(|space| space.free),
            "total": self.space.map(|space| space.total),
        })
    }

    #[must_use]
    pub(super) fn from_wire(wire: &Value) -> PlaceFacts {
        let flag = |key: &str| wire[key].as_bool().unwrap_or(false);
        let trash = ["home", "drive"]
            .into_iter()
            .find(|known| wire["trash"].as_str() == Some(known))
            .unwrap_or_else(|| PlaceFacts::default().trash);
        let space = wire["free"]
            .as_u64()
            .zip(wire["total"].as_u64())
            .map(|(free, total)| Space { free, total });
        PlaceFacts {
            exists: flag("exists"),
            readable: flag("readable"),
            writable: flag("writable"),
            trash,
            space,
        }
    }

    #[must_use]
    pub(super) fn inside_archive(found: bool) -> PlaceFacts {
        PlaceFacts {
            exists: found,
            readable: found,
            ..PlaceFacts::default()
        }
    }

    #[must_use]
    pub(super) fn of(path: &Path) -> PlaceFacts {
        PlaceFacts {
            exists: path.is_dir(),
            readable: access(path, rustix::fs::Access::READ_OK),
            writable: access(path, rustix::fs::Access::WRITE_OK),
            trash: trash::place_for(path, &trash::mount_table()).as_str(),
            space: Space::of(path),
        }
    }
}

fn place_state(path: &Path, folder: &Folder, memory: &Memory) -> Value {
    let listing = folder.listing.as_ref();
    let facts = folder.facts;
    let name = if path == xdg::home() {
        "Home".to_string()
    } else {
        places::folder_name(path)
    };
    let error = match listing {
        Some(Err(error)) => Some(match error.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => "missing",
            io::ErrorKind::PermissionDenied => "denied",
            _ => "failed",
        }),
        _ => None,
    };
    let read = listing.and_then(|listing| listing.as_ref().ok());
    let path_text = path.to_string_lossy();
    json!({
        "path": path_text,
        "name": name,
        "crumbs": crumbs(path),
        "exists": facts.exists,
        "readable": facts.readable,
        "writable": facts.writable,
        "trash": facts.trash,
        "free": facts.space.map(|space| space.free),
        "total": facts.space.map(|space| space.total),
        "view": memory.view(&path_text),
        "loading": listing.is_none(),
        "count": read.map_or(0, |listing| listing.entries.len()),
        "skipped": read.map_or(0, |listing| listing.skipped),
        "truncated": read.is_some_and(|listing| listing.truncated),
        "error": error,
        "archive": folder.archive,
    })
}

async fn built_listing(read: Read, path: PathBuf, generation: u64, mime: Arc<MimeDb>) -> Done {
    let facts = read.facts;
    let building = tokio::task::spawn_blocking(move || {
        let thumbs = ThumbnailCache::shared();
        let readers = Readers {
            mime: &mime,
            thumbs: &thumbs,
        };
        let listing = read.entries.map(|found| {
            let entries = found
                .into_iter()
                .map(|(name, facts)| {
                    let entry = readers.entry_from(&path.join(&name), &name, facts);
                    (name, entry)
                })
                .collect();
            Listing {
                entries,
                skipped: read.skipped,
                truncated: read.truncated,
            }
        });
        (path, listing)
    });
    let Ok((path, listing)) = building.await else {
        return Done::Finished;
    };
    Done::Listed {
        facts,
        path,
        generation,
        listing,
    }
}

async fn built_changes(
    found: Vec<(String, Option<Facts>)>,
    facts: PlaceFacts,
    path: PathBuf,
    generation: u64,
    mime: Arc<MimeDb>,
) -> Done {
    let building = tokio::task::spawn_blocking(move || {
        let thumbs = ThumbnailCache::shared();
        let readers = Readers {
            mime: &mime,
            thumbs: &thumbs,
        };
        let entries = found
            .into_iter()
            .map(|(name, facts)| {
                let entry = facts.map(|facts| readers.entry_from(&path.join(&name), &name, facts));
                (name, entry)
            })
            .collect();
        (path, entries)
    });
    let Ok((path, entries)) = building.await else {
        return Done::Finished;
    };
    Done::Changed {
        facts,
        path,
        generation,
        entries,
    }
}
