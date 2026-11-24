use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use mars_core_proto::Kind;
use serde_json::Value;
use tokio::task::JoinSet;

use super::Done;
use super::filter::{FilterName, RowFilter};
use super::folders::{self, FolderView, Folders, Publishing};
use super::memory::Memory;
use super::mime::MimeDb;
use super::special::SpecialDirs;
use super::watching::Watches;
use crate::hub::Hub;
use crate::module::{BoxFuture, Ctx, Host, Module};
use crate::modules::Quieters;
use crate::options::{Options, Profile};
use crate::util::arrivals::{self, Arrival, ArrivalBoard};
use crate::util::dead_mount::DeadMount;

const COPYING: &str = "files.test_copying";
const BIG: &str = "files.test_big";
const BIG_FOLDER_ENTRIES: usize = 20_000;
const TICKS: u32 = 10;

struct TopicsOnly;

impl Module for TopicsOnly {
    fn id(&self) -> &'static str {
        "files"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![(COPYING.into(), Kind::List), (BIG.into(), Kind::List)]
    }

    fn run(&self, _ctx: Ctx) -> BoxFuture {
        Box::pin(std::future::pending())
    }
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let root =
            std::env::temp_dir().join(format!("mars-core-folders-{}-{name}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(&root).unwrap();
        Scratch(root)
    }

    fn folder(&self, name: &str) -> PathBuf {
        let folder = self.0.join(name);
        fs::create_dir_all(&folder).unwrap();
        folder
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

struct Shown {
    hub: Hub,
    ctx: Ctx,
    folders: Folders,
    board: ArrivalBoard,
    mime: Arc<MimeDb>,
    memory: Memory,
    special: SpecialDirs,
}

impl Shown {
    fn new() -> Shown {
        let opts = Options {
            profile: Profile::Test,
            dir: PathBuf::new(),
            socket: PathBuf::new(),
            front: PathBuf::new(),
            pidfile: PathBuf::new(),
            observe: false,
            allow: BTreeSet::new(),
            modules: None,
            die_with_parent: false,
            stall_check: Duration::from_secs(1),
        };
        let hub = Hub::new(&opts);
        let module: Arc<dyn Module> = Arc::new(TopicsOnly);
        hub.declare_module(&module);
        let host = Host {
            hub: hub.clone(),
            opts: Arc::new(opts),
            quieters: Quieters::default(),
        };
        let ctx = Ctx::new("files", &host, hub.mailbox("files").unwrap());
        Shown {
            hub,
            ctx,
            folders: Folders::default(),
            board: ArrivalBoard::default(),
            mime: Arc::new(MimeDb::from_folders(vec![PathBuf::from("/usr/share/mime")])),
            memory: Memory::default(),
            special: SpecialDirs::read(),
        }
    }

    async fn open(&mut self, topic: &str, path: &Path) {
        let view = FolderView {
            order: "name".parse().unwrap(),
            hidden_shown: false,
            filter: FilterName::All,
            path: path.to_path_buf(),
        };
        let mut jobs = JoinSet::new();
        self.folders.open_view(topic, view, &mut jobs, &self.mime);
        while let Some(done) = jobs.join_next().await {
            if let Done::Listed {
                path,
                generation,
                listing,
                facts,
            } = done.unwrap()
            {
                self.folders.listed(&path, generation, listing, facts);
                self.publish(|folders, with| folders.publish_folder(&path, with));
            }
        }
    }

    fn publish(&mut self, publish: impl FnOnce(&mut Folders, &Publishing)) {
        let filter = |_: &FilterName| RowFilter::All;
        publish(
            &mut self.folders,
            &Publishing {
                ctx: &self.ctx,
                mime: &self.mime,
                memory: &self.memory,
                filter: &filter,
                arrivals: &self.board,
                special: &self.special,
            },
        );
    }

    fn arrive(&mut self, arrival: Arrival) {
        self.board.set(vec![arrival]);
        self.publish(Folders::publish_arrivals);
    }

    fn row(&self, topic: &str, id: &str) -> Value {
        let rows = self.hub.get(topic).unwrap();
        let found = rows.as_array().unwrap().iter().find(|row| row["id"] == id);
        found.cloned().unwrap_or(Value::Null)
    }
}

fn copying_into(folder: &Path, fraction: f64) -> Arrival {
    Arrival {
        folder: folder.to_path_buf(),
        name: "film.mkv".into(),
        job: "7".into(),
        fraction,
        total: 4096,
        merging: false,
    }
}

#[tokio::test]
async fn a_new_fraction_moves_only_the_arriving_row_and_matches_a_full_rebuild() {
    let scratch = Scratch::new("fraction");
    let into = scratch.folder("Into");
    fs::write(into.join("notes.txt"), "kept").unwrap();
    fs::write(into.join(arrivals::part_name("film.mkv", "7")), "part").unwrap();
    let mut shown = Shown::new();
    shown.open(COPYING, &into).await;
    assert_eq!(
        shown.row(COPYING, "film.mkv"),
        Value::Null,
        "hidden until it arrives"
    );

    shown.arrive(copying_into(&into, 0.25));
    let arriving = shown.row(COPYING, "film.mkv");
    assert_eq!(arriving["arriving"]["fraction"], 0.25);
    assert_eq!(arriving["size"], 4096);
    let notes = shown.row(COPYING, "notes.txt");

    shown.arrive(copying_into(&into, 0.5));
    let further = shown.row(COPYING, "film.mkv");
    assert_eq!(further["arriving"]["fraction"], 0.5);
    assert_eq!(further["arriving"]["job"], "7");
    assert_eq!(shown.row(COPYING, "notes.txt"), notes);
    let merged = shown.hub.get(COPYING).unwrap();
    shown.publish(|folders, with| folders.publish_folder(&into, with));
    assert_eq!(shown.hub.get(COPYING).unwrap(), merged);

    shown.board.set(Vec::new());
    shown.publish(Folders::publish_arrivals);
    assert_eq!(shown.row(COPYING, "film.mkv"), Value::Null);
}

#[tokio::test]
async fn copy_ticks_leave_a_big_folder_without_arrivals_alone() {
    let scratch = Scratch::new("ticks");
    let into = scratch.folder("Into");
    fs::write(into.join(arrivals::part_name("film.mkv", "7")), "part").unwrap();
    let big = scratch.folder("Big");
    for number in 0..BIG_FOLDER_ENTRIES {
        fs::write(big.join(format!("file {number}.txt")), "").unwrap();
    }
    let mut shown = Shown::new();
    shown.open(COPYING, &into).await;
    shown.open(BIG, &big).await;
    shown.arrive(copying_into(&into, 0.0));

    let started = Instant::now();
    shown.publish(|folders, with| folders.publish_folder(&big, with));
    let one_rebuild = started.elapsed();
    let started = Instant::now();
    for tick in 1..=TICKS {
        shown.arrive(copying_into(&into, f64::from(tick) / 100.0));
    }
    let ticks = started.elapsed();
    assert_eq!(shown.row(COPYING, "film.mkv")["arriving"]["fraction"], 0.1);
    assert!(
        ticks < one_rebuild,
        "{TICKS} ticks took {ticks:?}, one rebuild of the big folder {one_rebuild:?}"
    );
}

async fn next_events(folders: &Folders) -> Vec<crate::util::inotify::Event> {
    tokio::time::timeout(Duration::from_secs(5), folders.events())
        .await
        .expect("the folder's watch sends its events")
        .unwrap()
}

async fn land(shown: &mut Shown, jobs: &mut JoinSet<Done>) {
    while let Some(done) = jobs.join_next().await {
        let landed = match done.unwrap() {
            Done::Listed {
                path,
                generation,
                listing,
                facts,
            } => shown
                .folders
                .listed(&path, generation, listing, facts)
                .then_some(path),
            Done::Changed {
                path,
                generation,
                entries,
                facts,
            } => shown
                .folders
                .changed(&path, generation, entries, facts)
                .then_some(path),
            Done::NamesLost { path, generation } => {
                shown.folders.names_lost(&path, generation);
                None
            }
            _ => None,
        };
        if let Some(path) = landed {
            shown.publish(|folders, with| folders.publish_folder(&path, with));
        }
    }
}

#[tokio::test]
async fn changes_during_a_read_wait_for_it_and_are_read_after_it_lands() {
    let scratch = Scratch::new("busy");
    let busy = scratch.folder("Busy");
    fs::write(busy.join("first.txt"), "").unwrap();
    let mut shown = Shown::new();
    let view = FolderView {
        order: "name".parse().unwrap(),
        hidden_shown: false,
        filter: FilterName::All,
        path: busy.clone(),
    };
    let mut jobs = JoinSet::new();
    shown
        .folders
        .open_view(COPYING, view, &mut jobs, &shown.mime);
    fs::write(busy.join("late.txt"), "").unwrap();
    let events = next_events(&shown.folders).await;
    shown.folders.note_events(events);
    shown.folders.flush(&mut jobs, &shown.mime);
    assert_eq!(
        jobs.len(),
        1,
        "the running read is neither restarted nor joined"
    );

    land(&mut shown, &mut jobs).await;
    assert!(
        shown.folders.flush_at().is_some(),
        "what changed while reading is read once the read lands"
    );
    shown.folders.flush(&mut jobs, &shown.mime);
    land(&mut shown, &mut jobs).await;
    assert_eq!(shown.row(COPYING, "late.txt")["id"], "late.txt");
    assert_eq!(shown.row(COPYING, "first.txt")["id"], "first.txt");
}

#[tokio::test]
async fn a_name_read_that_panics_keeps_the_listing_and_reads_the_whole_folder_again() {
    let scratch = Scratch::new("names-lost");
    let into = scratch.folder("Into");
    fs::write(into.join("kept.txt"), "").unwrap();
    let mut shown = Shown::new();
    shown.open(COPYING, &into).await;
    fs::write(into.join("new.txt"), "").unwrap();
    let events = next_events(&shown.folders).await;
    shown.folders.note_events(events);
    let mut jobs = JoinSet::new();
    shown.folders.flush(&mut jobs, &shown.mime);
    let Some(Ok(Done::Changed {
        path, generation, ..
    })) = jobs.join_next().await
    else {
        panic!("a name read for new.txt");
    };

    let lost = folders::changed_or_lost(path, generation, |_| panic!("a broken name")).await;
    jobs.spawn(async move { lost });
    land(&mut shown, &mut jobs).await;
    assert_eq!(shown.row(COPYING, "kept.txt")["id"], "kept.txt");
    assert!(shown.folders.flush_at().is_some());

    shown.folders.flush(&mut jobs, &shown.mime);
    land(&mut shown, &mut jobs).await;
    assert_eq!(shown.row(COPYING, "new.txt")["id"], "new.txt");
}

#[tokio::test]
async fn a_folder_read_by_a_helper_is_not_live() {
    let scratch = Scratch::new("helped");
    let Ok(dead) = DeadMount::new(&scratch.0.join("dead")) else {
        return;
    };
    let local = scratch.folder("Local");
    let mut shown = Shown::new();
    let mut jobs = JoinSet::new();
    for (topic, path) in [(COPYING, &dead.path), (BIG, &local)] {
        shown
            .folders
            .open_place(topic, path.clone(), &mut jobs, &shown.mime);
    }
    jobs.abort_all();
    assert!(!shown.folders.live(&dead.path));
    assert!(shown.folders.live(&local));
}

#[tokio::test]
async fn a_watch_refused_on_re_arming_is_a_change_of_the_whole_folder() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new("refused");
    let later = scratch.0.join("Later");
    let mut watches = Watches::default();
    watches.hold(&later);
    assert!(watches.is_live(&later));
    fs::create_dir(&later).unwrap();
    fs::set_permissions(&later, fs::Permissions::from_mode(0o000)).unwrap();
    let events = tokio::time::timeout(Duration::from_secs(5), watches.events())
        .await
        .unwrap()
        .unwrap();
    let changes = watches.changes(events);
    fs::set_permissions(&later, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(!watches.is_live(&later));
    assert!(
        changes
            .iter()
            .any(|change| change.path == later && change.name.is_none())
    );
}
