use std::fs;
use std::io::{self, ErrorKind};
use std::os::fd::OwnedFd;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rustix::fs::{CWD, FileType, FlockOperation, Mode, OFlags, RenameFlags};
use rustix::io::Errno;
use serde_json::json;

use super::super::mime::MimeDb;
use super::StopsOnDrop;
use super::path::{Inside, split};
use crate::mailbox::CmdError;
use crate::modules::fileops::mounts::FILE_SYSTEM_LIMIT;
use crate::options::{Options, Profile};
use crate::util::fingerprint::Fingerprint;
use crate::util::helper::{Helper, HelperError};
use crate::util::wire_path::wire_path;
use crate::util::xdg;

const EXITS_WITH_THE_CALL: Duration = Duration::ZERO;
const PRIVATE: u32 = 0o700;
const PRIVATE_FILE: u32 = 0o600;
const WRITE_BITS: u32 = 0o222;
const MOST_UNPACKED_PER_ARCHIVE_BYTE: u64 = 1_000;
pub(super) const LARGEST_IN_MEMORY: u64 = 64 * 1024 * 1024;
const COPIES: &str = "files/archives";
const STAGING_PREFIX: &str = ".unpacking-";
const STARTING_PREFIX: &str = ".starting-";
const RUN_LOCK: &str = "lock";
const UNHELD_RUN_LOCK: &str = "lock.new";

static STAGINGS: AtomicU64 = AtomicU64::new(0);
static RUNS: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub(crate) struct CopyRoots {
    in_memory: Run,
    on_disk: Run,
}

#[derive(Clone, Debug)]
pub(crate) struct Run {
    copies: PathBuf,
    cap: Option<u64>,
    swept: Arc<OnceLock<()>>,
    claimed: Arc<Mutex<Option<Claimed>>>,
}

#[derive(Debug)]
struct Claimed {
    folder: PathBuf,
    _lock: OwnedFd,
}

impl CopyRoots {
    #[must_use]
    pub(crate) fn of(opts: &Options) -> CopyRoots {
        let (memory, disk) = match opts.profile {
            Profile::Live => (xdg::runtime().join("mars"), xdg::cache().join("mars")),
            _ => (opts.dir.join("memory"), opts.dir.join("disk")),
        };
        CopyRoots::under(&memory, &disk)
    }

    #[must_use]
    pub(crate) fn under(memory: &Path, disk: &Path) -> CopyRoots {
        CopyRoots::with_memory_cap(memory, disk, LARGEST_IN_MEMORY)
    }

    #[must_use]
    pub(super) fn with_memory_cap(memory: &Path, disk: &Path, cap: u64) -> CopyRoots {
        CopyRoots {
            in_memory: Run::under(memory, Some(cap)),
            on_disk: Run::under(disk, None),
        }
    }

    #[must_use]
    pub(crate) fn for_size(&self, size: Option<u64>) -> &Run {
        if size.is_some_and(|size| self.in_memory.cap.is_some_and(|cap| size <= cap)) {
            &self.in_memory
        } else {
            &self.on_disk
        }
    }

    pub(crate) fn sweep_earlier_runs(&self) {
        let roots = self.clone();
        std::thread::spawn(move || roots.remove_earlier_runs());
    }

    pub(super) fn remove_earlier_runs(&self) {
        for run in [&self.in_memory, &self.on_disk] {
            run.swept();
        }
    }
}

impl Run {
    fn under(base: &Path, cap: Option<u64>) -> Run {
        Run {
            copies: base.join(COPIES),
            cap,
            swept: Arc::new(OnceLock::new()),
            claimed: Arc::new(Mutex::new(None)),
        }
    }

    fn swept(&self) {
        self.swept
            .get_or_init(|| remove_abandoned_runs(&self.copies));
    }

    fn claimed(&self) -> std::sync::MutexGuard<'_, Option<Claimed>> {
        self.claimed.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn folder(&self) -> Result<PathBuf, CmdError> {
        self.swept();
        let mut held = self.claimed();
        if let Some(run) = held.as_ref() {
            return Ok(run.folder.clone());
        }
        let run = claimed(&self.copies).map_err(|error| {
            log::warn!(
                "files: no copy folder in {}: {error}",
                self.copies.display()
            );
            CmdError::new("failed", "There's no room to unpack into".to_string())
        })?;
        let folder = run.folder.clone();
        *held = Some(run);
        Ok(folder)
    }

    fn folder_holding(&self, identity: &str, inner: &str) -> Option<PathBuf> {
        let folder = self.claimed().as_ref()?.folder.join(identity);
        folder
            .join(inner)
            .symlink_metadata()
            .is_ok()
            .then_some(folder)
    }
}

fn claimed(copies: &Path) -> io::Result<Claimed> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE)
        .create(copies)?;
    let name = run_name();
    let starting = copies.join(format!("{STARTING_PREFIX}{name}"));
    fs::DirBuilder::new().mode(PRIVATE).create(&starting)?;
    let held = locked_run(&starting).and_then(|lock| {
        let folder = copies.join(&name);
        rustix::fs::renameat_with(CWD, &starting, CWD, &folder, RenameFlags::NOREPLACE)?;
        Ok(Claimed {
            folder,
            _lock: lock,
        })
    });
    if held.is_err() {
        remove_folder(&starting);
    }
    held
}

fn run_name() -> String {
    let started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let number = RUNS.fetch_add(1, Ordering::Relaxed);
    format!("{}-{started}-{number}", std::process::id())
}

fn locked_run(folder: &Path) -> io::Result<OwnedFd> {
    let unheld = folder.join(UNHELD_RUN_LOCK);
    let lock = rustix::fs::open(
        &unheld,
        OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY | OFlags::CLOEXEC,
        Mode::from_raw_mode(PRIVATE_FILE),
    )?;
    rustix::fs::flock(&lock, FlockOperation::NonBlockingLockExclusive)?;
    rustix::fs::renameat_with(
        CWD,
        &unheld,
        CWD,
        folder.join(RUN_LOCK),
        RenameFlags::NOREPLACE,
    )?;
    Ok(lock)
}

fn remove_abandoned_runs(copies: &Path) {
    let Ok(runs) = fs::read_dir(copies) else {
        return;
    };
    for run in runs.flatten() {
        let is_folder = run.file_type().is_ok_and(|kind| kind.is_dir());
        if is_folder && is_abandoned(&run.path()) {
            remove_folder(&run.path());
        }
    }
}

fn is_abandoned(run: &Path) -> bool {
    let starting = run
        .file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with(STARTING_PREFIX));
    match rustix::fs::open(
        run.join(RUN_LOCK),
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(lock) => {
            is_regular_file(&lock)
                && rustix::fs::flock(&lock, FlockOperation::NonBlockingLockExclusive).is_ok()
        }
        Err(Errno::NOENT) => !starting,
        Err(_) => false,
    }
}

fn is_regular_file(file: &OwnedFd) -> bool {
    rustix::fs::fstat(file)
        .is_ok_and(|found| FileType::from_raw_mode(found.st_mode) == FileType::RegularFile)
}

fn remove_if_empty(folder: &Path) {
    if let Err(error) = fs::remove_dir(folder) {
        log::debug!("files: {} stays: {error}", folder.display());
    }
}

pub(crate) fn remove_folder(folder: &Path) {
    match fs::remove_dir_all(folder) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => log::debug!("files: {} stays: {error}", folder.display()),
    }
}

#[must_use]
pub(crate) fn bomb_limit(archive_size: u64) -> u64 {
    archive_size.saturating_mul(MOST_UNPACKED_PER_ARCHIVE_BYTE)
}

struct Planned {
    inside: Inside,
    archive_size: u64,
    folder: PathBuf,
    staging: Option<PathBuf>,
}

impl Planned {
    fn target(&self) -> PathBuf {
        self.folder.join(&self.inside.inner)
    }

    fn copied(&self) -> Copied {
        Copied {
            path: self.target(),
            folder: self.folder.clone(),
            archive: self.inside.archive.clone(),
        }
    }
}

fn private_folder(path: &Path, recursive: bool) -> Result<(), CmdError> {
    fs::DirBuilder::new()
        .recursive(recursive)
        .mode(PRIVATE)
        .create(path)
        .map_err(|error| CmdError::new("failed", error.to_string()))
}

fn planned(path: &Path, mime: &MimeDb, run: &Run, spill: Option<&Run>) -> Result<Planned, Unpack> {
    let inside = split(path, mime)
        .filter(|inside| !inside.inner.is_empty())
        .ok_or_else(|| {
            CmdError::not_found(format!("{} isn't inside an archive", path.display()))
        })?;
    let archive = Fingerprint::read_through_links(&inside.archive)
        .map_err(|error| CmdError::not_found(io::Error::from(error).to_string()))?;
    let identity = archive.to_string();
    if let Some(folder) = spill.and_then(|disk| disk.folder_holding(&identity, &inside.inner)) {
        return Ok(Planned {
            inside,
            archive_size: archive.size(),
            folder,
            staging: None,
        });
    }
    let root = run.folder().map_err(Unpack::NoRoom)?;
    let folder = root.join(identity);
    match fs::DirBuilder::new().mode(PRIVATE).create(&folder) {
        Err(error) if error.kind() != ErrorKind::AlreadyExists => {
            return Err(CmdError::new("failed", error.to_string()).into());
        }
        _ => {}
    }
    let mut plan = Planned {
        inside,
        archive_size: archive.size(),
        folder,
        staging: None,
    };
    if plan.target().symlink_metadata().is_err() {
        plan.staging = Some(fresh_staging(&root)?);
    }
    Ok(plan)
}

fn fresh_staging(root: &Path) -> Result<PathBuf, CmdError> {
    loop {
        let number = STAGINGS.fetch_add(1, Ordering::Relaxed);
        let staging = root.join(format!("{STAGING_PREFIX}{number}"));
        match fs::DirBuilder::new().mode(PRIVATE).create(&staging) {
            Ok(()) => return Ok(staging),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(CmdError::new("failed", error.to_string())),
        }
    }
}

pub(crate) struct Unpacking {
    pub path: PathBuf,
    pub copies: CopyRoots,
    pub declared_size: Option<u64>,
    pub password: Option<String>,
    pub most: Option<u64>,
}

#[derive(Debug)]
pub(crate) struct Copied {
    pub path: PathBuf,
    pub folder: PathBuf,
    pub archive: PathBuf,
}

enum Unpack {
    PastMemory,
    NoRoom(CmdError),
    Refused(CmdError),
}

impl From<CmdError> for Unpack {
    fn from(error: CmdError) -> Unpack {
        Unpack::Refused(error)
    }
}

impl Unpack {
    fn answer(self) -> CmdError {
        match self {
            Unpack::PastMemory => too_big(),
            Unpack::NoRoom(error) | Unpack::Refused(error) => error,
        }
    }
}

pub(crate) async fn unpacked(asked: Unpacking, mime: Arc<MimeDb>) -> Result<Copied, CmdError> {
    let disk = asked.copies.on_disk.clone();
    let first = asked.copies.for_size(asked.declared_size).clone();
    let in_memory = first.cap.is_some();
    let spill = in_memory.then(|| disk.clone());
    match unpacked_under(&asked, first, spill, Arc::clone(&mime)).await {
        Err(Unpack::PastMemory | Unpack::NoRoom(_)) if in_memory => {
            unpacked_under(&asked, disk, None, mime)
                .await
                .map_err(Unpack::answer)
        }
        done => done.map_err(Unpack::answer),
    }
}

async fn unpacked_under(
    asked: &Unpacking,
    run: Run,
    spill: Option<Run>,
    mime: Arc<MimeDb>,
) -> Result<Copied, Unpack> {
    let path = asked.path.clone();
    let cap = run.cap;
    let planning = tokio::task::spawn_blocking(move || planned(&path, &mime, &run, spill.as_ref()));
    let plan = tokio::time::timeout(FILE_SYSTEM_LIMIT, planning)
        .await
        .map_err(|_| CmdError::unavailable("That place didn't answer in time".into()))?
        .map_err(|error| CmdError::new("failed", error.to_string()))??;
    let copied = plan.copied();
    let Some(staging) = plan.staging.clone() else {
        return Ok(copied);
    };
    let wanted = asked.most.unwrap_or_else(|| bomb_limit(plan.archive_size));
    let limit = cap.map_or(wanted, |cap| cap.min(wanted));
    let extracted = extracted_into_staging(&plan, &staging, asked.password.clone(), limit).await;
    let extracted = extracted.map_err(|error| match error {
        HelperError::Failed(failure) if failure.code == "bomb" && limit < wanted => {
            Unpack::PastMemory
        }
        HelperError::Failed(failure) if failure.code == "bomb" && asked.most.is_some() => {
            Unpack::Refused(too_big())
        }
        other => Unpack::Refused(failed(&other)),
    });
    tokio::task::spawn_blocking(move || {
        let placed = extracted.and_then(|()| placed(&plan, &staging).map_err(Unpack::from));
        remove_folder(&staging);
        if matches!(placed, Err(Unpack::PastMemory)) {
            remove_if_empty(&plan.folder);
        }
        placed
    })
    .await
    .map_err(|error| CmdError::new("failed", error.to_string()))??;
    Ok(copied)
}

async fn extracted_into_staging(
    plan: &Planned,
    staging: &Path,
    password: Option<String>,
    limit: u64,
) -> Result<(), HelperError> {
    let args = json!({
        "archive": wire_path(&plan.inside.archive),
        "into": wire_path(staging),
        "picks": [plan.inside.inner],
        "limit": limit,
        "password": password,
    });
    let helper = Helper::spawn(EXITS_WITH_THE_CALL)?;
    let _stops = StopsOnDrop(helper.clone());
    helper
        .call("archives.extract", args)?
        .answer()
        .await
        .map(|_| ())
}

fn too_big() -> CmdError {
    CmdError::new("too_big", "This file is too big to preview".to_string())
}

fn placed(plan: &Planned, staging: &Path) -> Result<(), CmdError> {
    let target = plan.target();
    if target.symlink_metadata().is_ok() {
        return Ok(());
    }
    let unpacked = staging.join(&plan.inside.inner);
    read_only(&unpacked);
    if let Some(parent) = target.parent() {
        private_folder(parent, true)?;
    }
    match rustix::fs::renameat_with(CWD, &unpacked, CWD, &target, RenameFlags::NOREPLACE) {
        Ok(()) | Err(Errno::EXIST) => Ok(()),
        Err(error) => Err(CmdError::new("failed", error.to_string())),
    }
}

fn read_only(path: &Path) {
    let Ok(meta) = path.symlink_metadata() else {
        return;
    };
    if meta.is_file() {
        let mode = meta.permissions().mode() & !WRITE_BITS;
        if let Err(error) = fs::set_permissions(path, fs::Permissions::from_mode(mode)) {
            log::debug!("files: {} stays writable: {error}", path.display());
        }
    }
}

fn failed(error: &HelperError) -> CmdError {
    match error {
        HelperError::Failed(failure) => {
            let code = match failure.code.as_str() {
                "encrypted" => "encrypted",
                "bomb" => "bomb",
                _ => "failed",
            };
            CmdError::new(code, failure.msg.clone())
        }
        other => CmdError::new("failed", other.to_string()),
    }
}
