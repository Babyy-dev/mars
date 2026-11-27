use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Map, Value, json};
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::Instant;

use super::super::fileops::mounts;
use super::Done;
use super::archive::{self, Shown};
use super::bookmarks;
use super::filter::{FilterName, RowFilter};
use super::folder_helpers::{FolderHelpers, Read};
use super::folder_read::{FolderRead, Part};
use super::listing::{Entry, Facts, Listing, Readers};
use super::memory::Memory;
use super::mime::MimeDb;
use super::order::Order;
use super::places::{self, Mode};
use super::shown_rows::{self, Shaping, ShownRows};
use super::special::SpecialDirs;
use super::thumbs::ThumbnailCache;
use super::trash;
use super::watching::{Change, Watches};
use crate::module::Ctx;
use crate::util::arrivals::{self, Arrival, ArrivalBoard};
use crate::util::heap;
use crate::util::inotify::{Event, Happened};
use crate::util::jobs::StopFlag;
use crate::util::wire_path::wire_path;
use crate::util::xdg;

const COALESCE: Duration = Duration::from_millis(150);
const BIG_VIEW: usize = 2_000;
const FOLLOW_SETTLES_AFTER: Duration = Duration::from_millis(70);

pub(super) struct FolderView {
    pub order: Order,
    pub hidden_shown: bool,
    pub filter: FilterName,
    pub path: PathBuf,
}

#[derive(Default)]
struct Folder {
    listing: Option<io::Result<Listing>>,
    filling: bool,
    gathering: Option<Listing>,
    facts: PlaceFacts,
    users: usize,
    generation: u64,
    reading: Option<Reading>,
    helped: bool,
    dirtied_while_reading: Dirty,
    archive: Value,
    arrivals: Vec<Arrival>,
    touched: BTreeSet<OsString>,
}

impl Folder {
    fn replace_listing(&mut self, listing: io::Result<Listing>) {
        if let (Some(Ok(was)), Ok(now)) = (&self.listing, &listing) {
            self.touched.extend(changed_names(was, now));
        }
        self.listing = Some(listing);
    }

    fn take_part(&mut self, part: Part) -> Option<FolderRead> {
        let last = part.rest.is_none();
        let shown_whole = matches!(self.listing, Some(Ok(_))) && !self.filling;
        if shown_whole {
            let gathered = self.gathering.get_or_insert_with(Listing::default);
            gathered.entries.extend(part.entries);
            gathered.truncated = part.truncated;
            if last && let Some(whole) = self.gathering.take() {
                self.replace_listing(Ok(whole));
            }
            return part.rest;
        }
        if !matches!(self.listing, Some(Ok(_))) {
            self.listing = Some(Ok(Listing::default()));
        }
        self.filling = !last;
        if let Some(Ok(listing)) = &mut self.listing {
            self.touched
                .extend(part.entries.iter().map(|(name, _)| name.clone()));
            listing.entries.extend(part.entries);
            listing.truncated = part.truncated;
        }
        part.rest
    }

    fn note_arrivals(&mut self, arrivals: Vec<Arrival>) {
        if arrivals == self.arrivals {
            return;
        }
        let was = std::mem::replace(&mut self.arrivals, arrivals);
        self.touched.extend(shown_rows::arrival_keys(&was));
        self.touched
            .extend(shown_rows::arrival_keys(&self.arrivals));
    }
}

fn changed_names(was: &Listing, now: &Listing) -> Vec<OsString> {
    let gone = was
        .entries
        .keys()
        .filter(|name| !now.entries.contains_key(*name));
    let new_or_changed = now
        .entries
        .iter()
        .filter(|(name, entry)| was.entries.get(*name) != Some(entry))
        .map(|(name, _)| name);
    gone.chain(new_or_changed).cloned().collect()
}

struct Reading {
    task: AbortHandle,
    stop: StopFlag,
}

impl Drop for Reading {
    fn drop(&mut self) {
        self.stop.set();
        self.task.abort();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReadStart {
    Now,
    AfterSettling,
}

pub(super) struct FolderPart {
    pub path: PathBuf,
    pub generation: u64,
    pub part: Part,
}

#[derive(Default)]
struct Dirty {
    names: BTreeSet<OsString>,
    whole: bool,
}

impl Dirty {
    fn is_empty(&self) -> bool {
        !self.whole && self.names.is_empty()
    }

    fn merge(&mut self, other: Dirty) {
        self.whole |= other.whole;
        self.names.extend(other.names);
    }
}

#[derive(Default)]
pub(super) struct Folders {
    watches: Watches,
    open: HashMap<PathBuf, Folder>,
    views: HashMap<String, FolderView>,
    shown: HashMap<String, ShownRows>,
    places: HashMap<String, PathBuf>,
    sidebars: HashMap<String, Mode>,
    recent: Vec<PathBuf>,
    dirty: HashMap<PathBuf, Dirty>,
    flush_at: Option<Instant>,
    generations: u64,
    helpers: FolderHelpers,
    watched_archives: HashMap<PathBuf, PathBuf>,
    touched_archives: BTreeMap<PathBuf, Happened>,
    last_new_follow: Option<Instant>,
}

pub(super) struct Publishing<'parts> {
    pub ctx: &'parts Ctx,
    pub mime: &'parts Arc<MimeDb>,
    pub memory: &'parts Memory,
    pub filter: &'parts dyn Fn(&FilterName) -> RowFilter,
    pub arrivals: &'parts ArrivalBoard,
    pub special: &'parts SpecialDirs,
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
        self.open.insert(
            path.to_path_buf(),
            Folder {
                users: 1,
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
        self.open.remove(path);
        self.dirty.remove(path);
        if mounts::stallable_top(path).is_none() {
            self.watches.release(path);
        }
    }

    fn read_whole(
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
            let helped = read_helped(self.helpers.clone(), top, path, generation, mime);
            jobs.spawn(settled(start, helped))
        } else {
            let first = read_first_part(path, generation, mime, stop.clone());
            jobs.spawn(settled(start, first))
        };
        folder.reading = Some(Reading { task, stop });
    }

    pub(super) fn note_events(&mut self, events: Vec<Event>) {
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
                read_sidebar(topic, *mode, &self.recent, jobs);
            }
        }
    }

    fn read_names(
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
                    built_changes(found, facts, path, generation, mime).await
                })
            }
            None => jobs.spawn(changed_or_lost(path, generation, move |path| {
                local_changes(path, names, generation, &mime)
            })),
        };
        folder.reading = Some(Reading {
            task,
            stop: StopFlag::default(),
        });
    }

    fn read_landed(&mut self, path: &Path, generation: u64) -> Option<&mut Folder> {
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

    pub(super) fn listed(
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

    pub(super) fn part_landed(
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
                let next = read_next_part(path.clone(), generation, rest, Arc::clone(mime));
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

    pub(super) fn names_lost(&mut self, path: &Path, generation: u64) {
        if self.read_landed(path, generation).is_none() {
            return;
        }
        self.dirty.entry(path.to_path_buf()).or_default().whole = true;
        self.flush_at = Some(Instant::now());
    }

    pub(super) fn changed(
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
                    && mounts::stallable_top(archive).is_none()
            }) else {
                continue;
            };
            self.watches.hold(parent);
            self.watched_archives
                .insert(archive.clone(), parent.to_path_buf());
        }
    }

    pub(super) fn take_touched_archives(&mut self) -> BTreeMap<PathBuf, Happened> {
        std::mem::take(&mut self.touched_archives)
    }

    pub(super) fn publish_folder(&mut self, path: &Path, with: &Publishing<'_>) {
        self.publish_rows(path, with);
        self.publish_place(path, with);
    }

    fn publish_rows(&mut self, path: &Path, with: &Publishing<'_>) {
        let Some(folder) = self.open.get_mut(path) else {
            return;
        };
        folder.note_arrivals(with.arrivals.in_folder(path));
        let touched = std::mem::take(&mut folder.touched);
        for (topic, view) in self.views.iter().filter(|(_, view)| view.path == path) {
            match &folder.listing {
                Some(Ok(listing)) => {
                    let shaping = Shaping::new(view, listing, &folder.arrivals, with);
                    publish_view(topic, &shaping, &mut self.shown, &touched);
                }
                Some(Err(_)) => {
                    self.shown.remove(topic);
                    with.ctx.list(topic, Vec::new());
                }
                None => {}
            }
        }
    }

    pub(super) fn publish_places(&self, with: &Publishing<'_>) {
        for path in self.open.keys() {
            self.publish_place(path, with);
        }
    }

    fn publish_place(&self, path: &Path, with: &Publishing<'_>) {
        let Some(folder) = self.open.get(path) else {
            return;
        };
        for (topic, _) in self
            .places
            .iter()
            .filter(|(_, place)| place.as_path() == path)
        {
            with.ctx.state(
                topic,
                place_state(path, folder, self.live(path), with.memory),
            );
        }
    }

    pub(super) fn live(&self, path: &Path) -> bool {
        self.open.get(path).is_some_and(|folder| !folder.helped) && self.watches.is_live(path)
    }

    pub(super) fn publish_arrivals(&mut self, with: &Publishing<'_>) {
        let mut moved = Vec::new();
        for (path, folder) in &mut self.open {
            let arrivals = with.arrivals.in_folder(path);
            if arrivals == folder.arrivals {
                continue;
            }
            if !arrivals::only_fractions_moved(&folder.arrivals, &arrivals) {
                moved.push(path.clone());
                continue;
            }
            folder.arrivals = arrivals;
            let Some(Ok(listing)) = &folder.listing else {
                continue;
            };
            for (topic, view) in self.views.iter().filter(|(_, view)| view.path == *path) {
                if let Some(rows) = self.shown.get(topic) {
                    let shaping = Shaping::new(view, listing, &folder.arrivals, with);
                    with.ctx.edit_list(topic, shaping.arriving_edits(rows));
                }
            }
        }
        for path in moved {
            self.publish_rows(&path, with);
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

fn publish_view(
    topic: &str,
    shaping: &Shaping<'_>,
    shown: &mut HashMap<String, ShownRows>,
    touched: &BTreeSet<OsString>,
) {
    let edits = shown
        .get_mut(topic)
        .and_then(|rows| shaping.edits(rows, touched));
    if let Some(edits) = edits {
        shaping.with.ctx.edit_list(topic, edits);
    } else {
        let (rows, values) = shaping.all();
        shown.insert(topic.to_string(), rows);
        shaping.with.ctx.list(topic, values);
    }
}

fn crumbs(path: &Path) -> Vec<Value> {
    let home = xdg::home();
    let (start, start_name) = if path.starts_with(&home) {
        (home.as_path(), "~")
    } else {
        (Path::new("/"), "/")
    };
    let mut crumbs = vec![json!({"name": start_name, "path": wire_path(start)})];
    let mut at = start.to_path_buf();
    for part in path
        .strip_prefix(start)
        .into_iter()
        .flat_map(Path::components)
    {
        at.push(part);
        crumbs.push(json!({"name": part.as_os_str().to_string_lossy(), "path": wire_path(&at)}));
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
            trash: trash::TrashPlace::Refused { why: "" }.as_str(),
            space: None,
        }
    }
}

impl PlaceFacts {
    #[must_use]
    pub(super) fn to_wire(self) -> Value {
        Value::Object(self.wire_fields())
    }

    fn wire_fields(self) -> Map<String, Value> {
        Map::from_iter([
            ("exists".into(), json!(self.exists)),
            ("readable".into(), json!(self.readable)),
            ("writable".into(), json!(self.writable)),
            ("trash".into(), json!(self.trash)),
            ("free".into(), json!(self.space.map(|space| space.free))),
            ("total".into(), json!(self.space.map(|space| space.total))),
        ])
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
            trash: trash::MountTable::read().place_for(path).as_str(),
            space: Space::of(path),
        }
    }
}

fn place_state(path: &Path, folder: &Folder, live: bool, memory: &Memory) -> Value {
    let listing = folder.listing.as_ref();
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
    let path_text = wire_path(path);
    let mut state = folder.facts.wire_fields();
    state.extend([
        ("path".into(), json!(path_text)),
        ("name".into(), json!(name)),
        ("crumbs".into(), json!(crumbs(path))),
        ("live".into(), json!(live)),
        ("view".into(), json!(memory.view(&path_text))),
        ("loading".into(), json!(listing.is_none() || folder.filling)),
        (
            "count".into(),
            json!(read.map_or(0, |listing| listing.entries.len())),
        ),
        (
            "truncated".into(),
            json!(read.is_some_and(|listing| listing.truncated)),
        ),
        ("error".into(), json!(error)),
        ("archive".into(), folder.archive.clone()),
    ]);
    Value::Object(state)
}

async fn settled(start: ReadStart, read: impl Future<Output = Done>) -> Done {
    if start == ReadStart::AfterSettling {
        tokio::time::sleep(FOLLOW_SETTLES_AFTER).await;
    }
    read.await
}

async fn read_helped(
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

async fn read_first_part(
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

async fn read_next_part(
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

async fn built_changes(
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

fn local_changes(path: PathBuf, names: BTreeSet<OsString>, generation: u64, mime: &MimeDb) -> Done {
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

pub(super) async fn changed_or_lost(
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
