use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::Instant;

use super::super::files::trash::{self, INFO_SUFFIX, Mount};
use super::super::files::watching::{Change, Watches};
use super::items::{Item, Reader, TrashListing};
use super::mount_notice::MountNotice;
use super::order::TrashOrder;
use super::roots::{self, Root};
use crate::mailbox::{Cmd, CmdError};
use crate::module::Ctx;
use crate::util::inotify::Event;
use crate::util::sleep_until;

const COALESCE: Duration = Duration::from_millis(150);
const FILE_SYSTEM_LIMIT: Duration = Duration::from_secs(2);
const WHOLE_SUMMARY: &str = "all";
const TRASH_PARTS: [&str; 2] = ["info", "files"];

#[derive(Default)]
enum Dirty {
    #[default]
    Clean,
    Names(BTreeSet<String>),
    Whole,
}

enum Touched {
    Item(String),
    Whole,
}

impl Dirty {
    fn note(&mut self, touched: Touched) {
        let Touched::Item(name) = touched else {
            *self = Dirty::Whole;
            return;
        };
        match self {
            Dirty::Whole => {}
            Dirty::Names(names) => {
                names.insert(name);
            }
            Dirty::Clean => *self = Dirty::Names(BTreeSet::from([name])),
        }
    }
}

#[derive(Default)]
struct Shelf {
    listing: TrashListing,
    held: Option<PathBuf>,
    busy: bool,
    unavailable: bool,
    dirty: Dirty,
}

struct Following {
    epoch: u64,
    reader: Arc<Reader>,
    shelves: BTreeMap<Root, Shelf>,
    watches: Watches,
    mounts: Option<MountNotice>,
    flush_at: Option<Instant>,
}

enum Read {
    Whole(TrashListing),
    Named(Vec<(String, Option<Item>)>),
}

enum Done {
    Mounts {
        epoch: u64,
        mounts: Vec<Mount>,
    },
    Read {
        epoch: u64,
        root: Root,
        read: Option<Read>,
    },
    Hung {
        epoch: u64,
        root: Root,
        still: JoinHandle<Read>,
    },
}

pub(super) struct Serving {
    ctx: Ctx,
    lists: HashMap<String, TrashOrder>,
    summaries: HashSet<String>,
    following: Option<Following>,
    epochs: u64,
    jobs: JoinSet<Done>,
}

async fn watch_events(following: Option<&Following>) -> io::Result<Vec<Event>> {
    match following {
        Some(following) => following.watches.events().await,
        None => std::future::pending().await,
    }
}

async fn mounts_changed(following: Option<&Following>) -> io::Result<()> {
    match following.and_then(|following| following.mounts.as_ref()) {
        Some(mounts) => mounts.changed().await,
        None => std::future::pending().await,
    }
}

fn hold(watches: &mut Watches, trash: &Path) {
    for part in TRASH_PARTS {
        watches.hold(&trash.join(part));
    }
}

fn release(watches: &mut Watches, trash: &Path) {
    for part in TRASH_PARTS {
        watches.release(&trash.join(part));
    }
}

fn touched(change: &Change) -> Option<Touched> {
    let part = change.path.file_name()?;
    let Some(name) = &change.name else {
        return Some(Touched::Whole);
    };
    if part == "info" {
        return Some(Touched::Item(name.strip_suffix(INFO_SUFFIX)?.to_string()));
    }
    Some(Touched::Item(name.clone()))
}

impl Following {
    fn shelf_of(&mut self, change: &Change) -> Option<&mut Shelf> {
        let trash = change.path.parent()?;
        self.shelves
            .values_mut()
            .find(|shelf| shelf.held.as_deref() == Some(trash))
    }

    fn note_events(&mut self, events: Vec<Event>) {
        for change in self.watches.changes(events) {
            let Some(touched) = touched(&change) else {
                continue;
            };
            if let Some(shelf) = self.shelf_of(&change) {
                shelf.dirty.note(touched);
                self.flush_at
                    .get_or_insert_with(|| Instant::now() + COALESCE);
            }
        }
    }

    fn rows(&self, order: TrashOrder) -> Vec<Value> {
        let mut items: Vec<(&Root, &Path, &Item)> = Vec::new();
        for (root, shelf) in &self.shelves {
            let Some(trash) = shelf.listing.trash.as_deref() else {
                continue;
            };
            items.extend(shelf.listing.items.values().map(|item| (root, trash, item)));
        }
        items.sort_by(|(_, _, a), (_, _, b)| order.compare(a, b));
        items
            .into_iter()
            .map(|(root, trash, item)| item.row(trash, root))
            .collect()
    }

    fn summary(&self) -> Value {
        let mut trashes = Vec::new();
        let mut unavailable = Vec::new();
        let mut skipped = 0;
        let mut truncated = false;
        for (root, shelf) in &self.shelves {
            if shelf.unavailable {
                unavailable.push(root.top().map(Path::to_string_lossy));
            }
            skipped += shelf.listing.skipped;
            truncated |= shelf.listing.truncated;
            if let Some(trash) = &shelf.listing.trash {
                trashes.push(json!({
                    "top": root.top().map(Path::to_string_lossy),
                    "path": trash.to_string_lossy(),
                    "count": shelf.listing.items.len(),
                }));
            }
        }
        let count: usize = self
            .shelves
            .values()
            .map(|shelf| shelf.listing.items.len())
            .sum();
        json!({
            "count": count,
            "empty": count == 0,
            "trashes": trashes,
            "skipped": skipped,
            "truncated": truncated,
            "unavailable": unavailable,
        })
    }
}

impl Serving {
    pub(super) fn new(ctx: Ctx) -> Serving {
        Serving {
            ctx,
            lists: HashMap::new(),
            summaries: HashSet::new(),
            following: None,
            epochs: 0,
            jobs: JoinSet::new(),
        }
    }

    pub(super) async fn run(mut self) -> anyhow::Result<()> {
        loop {
            let flush_at = self
                .following
                .as_ref()
                .and_then(|following| following.flush_at);
            tokio::select! {
                cmd = self.ctx.cmd() => self.answer(cmd).await,
                events = watch_events(self.following.as_ref()) => {
                    if let Some(following) = &mut self.following {
                        following.note_events(events?);
                    }
                }
                changed = mounts_changed(self.following.as_ref()) => {
                    changed?;
                    self.read_mounts();
                }
                () = sleep_until(flush_at) => self.flush(),
                Some(done) = self.jobs.join_next(), if !self.jobs.is_empty() => {
                    if let Ok(done) = done {
                        self.finished(done);
                    }
                }
            }
        }
    }

    async fn answer(&mut self, cmd: Cmd) {
        match cmd.verb.as_str() {
            "topic.open" => self.open_topic(&cmd.args).await,
            "topic.close" => self.close_topic(&cmd.args),
            verb => cmd
                .reply
                .err(CmdError::unknown(format!("no command {verb}"))),
        }
    }

    async fn open_topic(&mut self, args: &Value) {
        let topic = args["topic"].as_str().unwrap_or_default().to_string();
        let parts: Vec<&str> = args["args"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let family = topic
            .split_once('/')
            .map_or(topic.as_str(), |(family, _)| family);
        match (family, parts.as_slice()) {
            ("trash.items", [order]) if let Ok(order) = order.parse() => {
                self.lists.insert(topic, order);
            }
            ("trash.summary", [WHOLE_SUMMARY]) => {
                self.summaries.insert(topic);
            }
            ("trash.items", _) => {
                log::info!("trash: {topic} names no order");
                self.ctx.list(&topic, Vec::new());
                return;
            }
            _ => {
                log::info!("trash: {topic} names nothing to show");
                self.ctx.state(&topic, json!({"error": "failed"}));
                return;
            }
        }
        if self.following.is_none() {
            self.start_following().await;
        } else {
            self.publish();
        }
    }

    fn close_topic(&mut self, args: &Value) {
        let topic = args["topic"].as_str().unwrap_or_default();
        self.lists.remove(topic);
        self.summaries.remove(topic);
        if self.lists.is_empty() && self.summaries.is_empty() {
            self.following = None;
        }
    }

    async fn start_following(&mut self) {
        let Ok(reader) = tokio::task::spawn_blocking(Reader::load).await else {
            log::warn!("trash: the MIME tables could not be loaded");
            return;
        };
        let mounts = MountNotice::open()
            .inspect_err(|error| log::warn!("trash: drives coming and going go unseen: {error}"))
            .ok();
        self.epochs += 1;
        self.following = Some(Following {
            epoch: self.epochs,
            reader: Arc::new(reader),
            shelves: BTreeMap::new(),
            watches: Watches::default(),
            mounts,
            flush_at: None,
        });
        self.read_mounts();
    }

    fn read_mounts(&mut self) {
        let Some(following) = &self.following else {
            return;
        };
        let epoch = following.epoch;
        self.jobs.spawn_blocking(move || Done::Mounts {
            epoch,
            mounts: trash::mount_table(),
        });
    }

    fn following_in(&mut self, epoch: u64) -> Option<&mut Following> {
        self.following
            .as_mut()
            .filter(|following| following.epoch == epoch)
    }

    fn finished(&mut self, done: Done) {
        match done {
            Done::Mounts { epoch, mounts } => self.mounts_read(epoch, &mounts),
            Done::Read { epoch, root, read } => self.trash_read(epoch, &root, read),
            Done::Hung { epoch, root, still } => {
                let Some(following) = self.following_in(epoch) else {
                    return;
                };
                if let Some(shelf) = following.shelves.get_mut(&root) {
                    shelf.unavailable = true;
                }
                self.jobs.spawn(async move {
                    Done::Read {
                        epoch,
                        root,
                        read: still.await.ok(),
                    }
                });
                self.publish();
            }
        }
    }

    fn mounts_read(&mut self, epoch: u64, mounts: &[Mount]) {
        let Some(following) = self.following_in(epoch) else {
            return;
        };
        let wanted = roots::roots(mounts, &trash::home_trash());
        let gone: Vec<Root> = following
            .shelves
            .keys()
            .filter(|root| !wanted.contains(root))
            .cloned()
            .collect();
        for root in gone {
            if let Some(held) = following.shelves.remove(&root).and_then(|shelf| shelf.held) {
                release(&mut following.watches, &held);
            }
        }
        for root in wanted {
            following.shelves.entry(root).or_insert_with(|| Shelf {
                dirty: Dirty::Whole,
                ..Shelf::default()
            });
        }
        self.flush();
        self.publish();
    }

    fn trash_read(&mut self, epoch: u64, root: &Root, read: Option<Read>) {
        let Some(following) = self.following_in(epoch) else {
            return;
        };
        let Some(shelf) = following.shelves.get_mut(root) else {
            return;
        };
        shelf.busy = false;
        shelf.unavailable = false;
        match read {
            Some(Read::Whole(listing)) => {
                if shelf.held != listing.waited_for {
                    if let Some(held) = shelf.held.take() {
                        release(&mut following.watches, &held);
                    }
                    if let Some(waited_for) = &listing.waited_for {
                        hold(&mut following.watches, waited_for);
                    }
                    shelf.held.clone_from(&listing.waited_for);
                }
                shelf.listing = listing;
            }
            Some(Read::Named(items)) => {
                for (name, item) in items {
                    match item {
                        Some(item) => shelf.listing.items.insert(name, item),
                        None => shelf.listing.items.remove(&name),
                    };
                }
            }
            None => shelf.dirty.note(Touched::Whole),
        }
        if !matches!(shelf.dirty, Dirty::Clean) {
            following
                .flush_at
                .get_or_insert_with(|| Instant::now() + COALESCE);
        }
        self.publish();
    }

    fn flush(&mut self) {
        let Some(following) = &mut self.following else {
            return;
        };
        following.flush_at = None;
        let mut reads = Vec::new();
        for (root, shelf) in &mut following.shelves {
            if shelf.busy || matches!(shelf.dirty, Dirty::Clean) {
                continue;
            }
            let read = match (std::mem::take(&mut shelf.dirty), &shelf.listing.trash) {
                (Dirty::Names(names), Some(trash)) => Some(Pending::Named {
                    trash: trash.clone(),
                    names: names.into_iter().collect(),
                }),
                _ => None,
            };
            shelf.busy = true;
            reads.push((root.clone(), read.unwrap_or(Pending::Whole)));
        }
        let epoch = following.epoch;
        let reader = Arc::clone(&following.reader);
        for (root, pending) in reads {
            self.spawn_read(epoch, root, Arc::clone(&reader), pending);
        }
    }

    fn spawn_read(&mut self, epoch: u64, root: Root, reader: Arc<Reader>, pending: Pending) {
        let read_root = root.clone();
        let mut handle = tokio::task::spawn_blocking(move || match pending {
            Pending::Whole => Read::Whole(reader.whole(&read_root)),
            Pending::Named { trash, names } => {
                Read::Named(reader.named(&trash, &read_root, &names))
            }
        });
        self.jobs.spawn(async move {
            match tokio::time::timeout(FILE_SYSTEM_LIMIT, &mut handle).await {
                Ok(read) => Done::Read {
                    epoch,
                    root,
                    read: read.ok(),
                },
                Err(_) => Done::Hung {
                    epoch,
                    root,
                    still: handle,
                },
            }
        });
    }

    fn publish(&self) {
        let Some(following) = &self.following else {
            return;
        };
        let first_read_done = following
            .shelves
            .get(&Root::Home)
            .is_some_and(|shelf| shelf.held.is_some());
        if !first_read_done {
            return;
        }
        for (topic, order) in &self.lists {
            self.ctx.list(topic, following.rows(*order));
        }
        if !self.summaries.is_empty() {
            let summary = following.summary();
            for topic in &self.summaries {
                self.ctx.state(topic, summary.clone());
            }
        }
    }
}

enum Pending {
    Whole,
    Named { trash: PathBuf, names: Vec<String> },
}
