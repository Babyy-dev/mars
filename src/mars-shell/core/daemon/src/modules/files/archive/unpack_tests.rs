use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::json;
use tokio::task::JoinSet;

use super::password::{Lock, Prompter};
use super::unlocked::Unlocked;
use super::unpack::{CopyRoots, LARGEST_IN_MEMORY};
use super::{Archives, Opened, State, Step};
use crate::hub::Hub;
use crate::options::{Options, Profile};
use crate::util::fingerprint::Fingerprint;
use crate::util::inotify::Happened;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let root = std::env::temp_dir().join(format!("mars-unpack-{name}-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(&root).unwrap();
        Scratch(root)
    }

    fn roots(&self) -> CopyRoots {
        CopyRoots::under(&self.memory(), &self.disk())
    }

    fn memory(&self) -> PathBuf {
        self.0.join("memory")
    }

    fn disk(&self) -> PathBuf {
        self.0.join("disk")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn filled(folder: &Path) -> PathBuf {
    fs::create_dir_all(folder).unwrap();
    fs::write(folder.join("kept.txt"), "k").unwrap();
    folder.to_path_buf()
}

fn claimed(roots: &CopyRoots, size: Option<u64>) -> PathBuf {
    filled(&roots.for_size(size).folder().unwrap())
}

fn wait_for_forked_children_to_let_go(lock: &Path) {
    let Ok(file) = fs::File::open(lock) else {
        return;
    };
    let deadline = Instant::now() + Duration::from_mins(1);
    while rustix::fs::flock(&file, rustix::fs::FlockOperation::NonBlockingLockExclusive).is_err() {
        assert!(Instant::now() < deadline, "{} stays held", lock.display());
        std::thread::sleep(Duration::from_millis(5));
    }
    rustix::fs::flock(&file, rustix::fs::FlockOperation::Unlock).unwrap();
}

#[test]
fn the_start_sweep_removes_only_runs_no_one_holds_under_files_archives() {
    let scratch = Scratch::new("sweep");
    let copies = scratch.memory().join("files/archives");
    let dead = {
        let earlier = scratch.roots();
        claimed(&earlier, Some(1))
    };
    let ours = scratch.roots();
    let (ours_in_memory, ours_on_disk) = (claimed(&ours, Some(1)), claimed(&ours, None));
    let live = scratch.roots();
    let live_folder = claimed(&live, Some(1));
    let same_pid_after_a_crash = copies.join(format!("{}-1-0", std::process::id()));
    filled(&same_pid_after_a_crash);
    fs::write(same_pid_after_a_crash.join("lock"), "").unwrap();
    let old_layout = filled(
        &scratch
            .disk()
            .join("files/archives/66306-1234-5-1795454808"),
    );
    let parent_pid = filled(&copies.join(std::os::unix::process::parent_id().to_string()));
    let starting = filled(&copies.join(".starting-9-9-9"));
    let stray_file = copies.join("stray");
    fs::write(&stray_file, "s").unwrap();
    let outside = filled(&scratch.0.join("outside"));
    symlink(&outside, copies.join("linked")).unwrap();
    let pages = filled(&scratch.disk().join("files/pages"));
    let beside = filled(&scratch.memory().join("files/archives-old"));
    wait_for_forked_children_to_let_go(&dead.join("lock"));

    scratch.roots().remove_earlier_runs();

    for gone in [&dead, &same_pid_after_a_crash, &old_layout, &parent_pid] {
        assert!(!gone.exists(), "{} stays", gone.display());
    }
    for kept in [
        &ours_in_memory,
        &ours_on_disk,
        &live_folder,
        &starting,
        &outside,
        &pages,
        &beside,
    ] {
        assert!(kept.join("kept.txt").exists(), "{} went", kept.display());
    }
    assert!(stray_file.exists());
    assert!(copies.join("linked").symlink_metadata().is_ok());
    drop(live);
}

#[test]
fn entries_up_to_64_mib_go_to_memory_and_bigger_or_unknown_ones_to_disk() {
    let scratch = Scratch::new("routing");
    let roots = scratch.roots();
    let in_memory = scratch.memory().join("files/archives");
    let on_disk = scratch.disk().join("files/archives");
    let lands = |size| roots.for_size(size).folder().unwrap();
    assert!(lands(Some(LARGEST_IN_MEMORY)).starts_with(&in_memory));
    assert!(lands(Some(LARGEST_IN_MEMORY + 1)).starts_with(&on_disk));
    assert!(lands(None).starts_with(&on_disk));
}

#[test]
fn a_first_claim_sweeps_before_it_claims_and_keeps_what_it_cant_prove_abandoned() {
    let scratch = Scratch::new("first-claim");
    let copies = scratch.disk().join("files/archives");
    let dead = {
        let earlier = scratch.roots();
        claimed(&earlier, None)
    };
    let half_started = filled(&copies.join(".starting-1-1-1"));
    fs::write(half_started.join("lock.new"), "").unwrap();
    let piped = filled(&copies.join("2-2-2"));
    rustix::fs::mknodat(
        rustix::fs::CWD,
        piped.join("lock"),
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::from_raw_mode(0o600),
        0,
    )
    .unwrap();
    wait_for_forked_children_to_let_go(&dead.join("lock"));

    let ours = claimed(&scratch.roots(), None);

    assert!(!dead.exists(), "the claim came before the sweep");
    for kept in [&ours, &half_started, &piped] {
        assert!(kept.join("kept.txt").exists(), "{} went", kept.display());
    }
}

#[test]
fn a_claim_that_failed_is_tried_again_on_the_next_use() {
    let scratch = Scratch::new("claim-again");
    fs::write(scratch.memory(), "not a folder yet").unwrap();
    let roots = scratch.roots();
    let in_memory = roots.for_size(Some(1));
    assert_eq!(in_memory.folder().unwrap_err().code, "failed");

    fs::remove_file(scratch.memory()).unwrap();

    let folder = in_memory.folder().unwrap();
    assert!(folder.starts_with(scratch.memory().join("files/archives")));
    assert!(folder.join("lock").is_file());
}

fn archives(roots: CopyRoots) -> Archives {
    let hub = Hub::new(&Options {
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
    });
    Archives::new(
        Prompter {
            hub,
            owner: "files",
        },
        roots,
        Unlocked::default(),
    )
}

#[tokio::test]
async fn a_reread_of_an_unchanged_archive_keeps_its_copies_and_a_changed_one_drops_the_old() {
    let scratch = Scratch::new("reread");
    let archive = scratch.0.join("a.zip");
    fs::write(&archive, "not really a zip").unwrap();
    let identity = Fingerprint::read_through_links(&archive).unwrap();
    let mut archives = archives(scratch.roots());
    let run = scratch.0.join("run");
    let current = run.join(identity.to_string());
    let older = run.join("64769-1-2-3");
    archives.open.insert(
        archive.clone(),
        Opened {
            state: State::loading(),
            generation: 0,
            reading: None,
            folders: HashMap::new(),
            lock: Lock::default(),
            identity: None,
        },
    );
    archives.made.insert(
        archive.clone(),
        HashSet::from([current.clone(), older.clone()]),
    );
    let mut jobs = JoinSet::new();

    archives.reread(&archive, Happened::ATTRIB, &mut jobs);
    assert!(archives.take_stale_copies().is_empty());

    let generation = archives.open[&archive].generation;
    let listed = json!({"identity": identity});
    archives.stepped(
        archive.clone(),
        generation,
        Step::Listed(Ok(listed)),
        &mut jobs,
    );

    assert_eq!(archives.take_stale_copies(), [older]);
    assert_eq!(archives.made[&archive], HashSet::from([current.clone()]));

    archives.reread(
        &archive,
        Happened::ATTRIB | Happened::CLOSE_WRITE,
        &mut jobs,
    );
    assert_eq!(
        archives.take_stale_copies(),
        [current],
        "a rewrite with its mtime put back keeps the name, not the copy"
    );
    assert!(!archives.made.contains_key(&archive));
    jobs.abort_all();
}
