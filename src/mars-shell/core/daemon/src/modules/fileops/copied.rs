use std::ffi::{OsStr, OsString};
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};

use rustix::fs::{
    AtFlags, FileType, Mode, OFlags, RenameFlags, Stat, Statx, StatxFlags, StatxTimestamp,
};
use rustix::io::Errno;

use super::super::files::trash::MountTable;
use super::job::{ItemError, ProblemCode};
use super::mounts::{self, MountKind};
use super::placing::Placer;
use super::walking::{self, Folder};
use super::work::Work;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Leftover {
    Gone,
    Untouched,
    Stayed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Matching {
    ByIdentity,
    ByPlace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lookup {
    Cached,
    FromTheSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Source {
    pub matching: Matching,
    pub lookup: Lookup,
}

impl Source {
    #[must_use]
    pub(super) fn on(table: &MountTable, folder: &Path) -> Source {
        let matching = if mounts::keeps_inode_identity(table, folder) {
            Matching::ByIdentity
        } else {
            Matching::ByPlace
        };
        let lookup = if MountKind::within(table, folder).may_stall() {
            Lookup::FromTheSource
        } else {
            Lookup::Cached
        };
        Source { matching, lookup }
    }
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Inode { device: u64, inode: u64 },
    Place(Box<Path>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Moment {
    seconds: i64,
    nanos: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Version {
    size: u64,
    modified_seconds: i64,
    changed_seconds: i64,
    modified_nanos: u32,
    changed_nanos: u32,
    kind: FileType,
}

impl Version {
    fn still(&self, now: &Version, checks_changed: bool) -> bool {
        if self.kind != now.kind {
            return false;
        }
        if self.kind == FileType::Directory {
            return true;
        }
        self.size == now.size
            && self.modified() == now.modified()
            && (!checks_changed || self.changed() == now.changed())
    }

    fn modified(&self) -> Moment {
        Moment {
            seconds: self.modified_seconds,
            nanos: self.modified_nanos,
        }
    }

    fn changed(&self) -> Moment {
        Moment {
            seconds: self.changed_seconds,
            nanos: self.changed_nanos,
        }
    }

    fn set_changed(&mut self, changed: Moment) {
        self.changed_seconds = changed.seconds;
        self.changed_nanos = changed.nanos;
    }

    fn of(size: u64, modified: Moment, changed: Moment, kind: FileType) -> Version {
        Version {
            size,
            modified_seconds: modified.seconds,
            changed_seconds: changed.seconds,
            modified_nanos: modified.nanos,
            changed_nanos: changed.nanos,
            kind,
        }
    }
}

struct Entry {
    device: u64,
    inode: u64,
    has_other_names: bool,
    version: Version,
}

impl Entry {
    fn of(stat: &Stat) -> Entry {
        Entry {
            device: stat.st_dev,
            inode: stat.st_ino,
            has_other_names: stat.st_nlink > 1,
            version: Version::of(
                walking::size_of(stat),
                moment(stat.st_mtime, stat.st_mtime_nsec),
                moment(stat.st_ctime, stat.st_ctime_nsec),
                walking::file_type(stat),
            ),
        }
    }

    fn looked_up(looked: &Statx) -> Entry {
        Entry {
            device: rustix::fs::makedev(looked.stx_dev_major, looked.stx_dev_minor),
            inode: looked.stx_ino,
            has_other_names: looked.stx_nlink > 1,
            version: Version::of(
                looked.stx_size,
                looked_moment(looked.stx_mtime),
                looked_moment(looked.stx_ctime),
                FileType::from_raw_mode(u32::from(looked.stx_mode)),
            ),
        }
    }

    fn is_folder(&self) -> bool {
        self.version.kind == FileType::Directory
    }
}

#[derive(Debug)]
pub(super) struct Copied {
    source: Source,
    item: PathBuf,
    landed: Vec<(Key, Version)>,
    staying: Vec<Key>,
}

impl Copied {
    #[must_use]
    pub(super) fn new(source: Source, item: &Path, scanned_entries: usize) -> Copied {
        Copied {
            source,
            item: item.to_path_buf(),
            landed: Vec::with_capacity(scanned_entries),
            staying: Vec::new(),
        }
    }

    pub(super) fn note(&mut self, folder: &Folder, name: &OsStr, source: &Stat, whole: bool) {
        let entry = Entry::of(source);
        let key = self.key(folder, name, &entry);
        if whole {
            self.landed.push((key, entry.version));
        } else if !entry.is_folder() && entry.has_other_names {
            self.staying.push(key);
        }
    }

    pub(super) fn remove_from(
        mut self,
        folder: &Folder,
        name: &OsStr,
        work: &Work,
    ) -> Result<Leftover, ItemError> {
        self.landed
            .sort_unstable_by(|(one, _), (other, _)| one.cmp(other));
        self.staying.sort_unstable();
        work.checkpoint()?;
        let Some(top) = self.found(folder, name)? else {
            return Ok(Leftover::Gone);
        };
        let mut removal = Removal {
            device: top.device,
            copied: self,
            placer: Placer::new(work.id, MountKind::Local),
            work,
        };
        match removal.removed_entry(folder, name, &top)? {
            Leftover::Untouched if !removal.copied.landed.is_empty() => Ok(Leftover::Stayed),
            leftover => Ok(leftover),
        }
    }

    fn found(&self, folder: &Folder, name: &OsStr) -> Result<Option<Entry>, ItemError> {
        match self.look_up(folder, name, AtFlags::empty()) {
            Ok(entry) => Ok(Some(entry)),
            Err(Errno::NOENT) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn same_one(&self, before: &Entry, after: &Entry) -> bool {
        let same_inode = self.source.matching == Matching::ByPlace
            || (before.device, before.inode) == (after.device, after.inode);
        same_inode && before.version.still(&after.version, false)
    }

    fn follow_other_names(&mut self, inode: &OwnedFd, key: &Key, removed: &Entry) {
        if self.checks_changed()
            && removed.has_other_names
            && let Ok(after) = self.look_up(inode, "", AtFlags::EMPTY_PATH)
        {
            self.expect_changed(key, after.version.changed());
        }
    }

    fn expect_changed(&mut self, key: &Key, changed: Moment) {
        let first = self.landed.partition_point(|(landed, _)| landed < key);
        for (_, version) in self.landed[first..]
            .iter_mut()
            .take_while(|(landed, _)| landed == key)
        {
            version.set_changed(changed);
        }
    }

    fn unchanged(&self, key: &Key, now: &Version) -> Option<bool> {
        if self.staying.binary_search(key).is_ok() {
            return None;
        }
        let first = self.landed.partition_point(|(landed, _)| landed < key);
        let mut versions = self.landed[first..]
            .iter()
            .take_while(|(landed, _)| landed == key)
            .peekable();
        versions.peek()?;
        let checks_changed = self.checks_changed();
        Some(versions.all(|(_, landed)| landed.still(now, checks_changed)))
    }

    fn checks_changed(&self) -> bool {
        self.source.matching == Matching::ByIdentity
    }

    fn look_up<P: rustix::path::Arg>(
        &self,
        at: impl AsFd,
        name: P,
        flags: AtFlags,
    ) -> Result<Entry, Errno> {
        let sync = match self.source.lookup {
            Lookup::Cached => AtFlags::empty(),
            Lookup::FromTheSource => AtFlags::STATX_FORCE_SYNC,
        };
        let looked = rustix::fs::statx(
            at,
            name,
            flags | sync | AtFlags::SYMLINK_NOFOLLOW,
            StatxFlags::BASIC_STATS,
        )?;
        Ok(Entry::looked_up(&looked))
    }

    fn key(&self, folder: &Folder, name: &OsStr, entry: &Entry) -> Key {
        match self.source.matching {
            Matching::ByIdentity => Key::Inode {
                device: entry.device,
                inode: entry.inode,
            },
            Matching::ByPlace => {
                let path = folder.path_of(name);
                Key::Place(path.strip_prefix(&self.item).unwrap_or(&path).into())
            }
        }
    }
}

struct Removal<'work> {
    copied: Copied,
    placer: Placer,
    work: &'work Work,
    device: u64,
}

impl Removal<'_> {
    fn removed(&mut self, folder: &Folder, name: &OsStr) -> Result<Leftover, ItemError> {
        self.work.checkpoint()?;
        let Some(entry) = self.copied.found(folder, name)? else {
            return Ok(Leftover::Gone);
        };
        if entry.device != self.device {
            return Ok(Leftover::Stayed);
        }
        self.removed_entry(folder, name, &entry)
    }

    fn removed_entry(
        &mut self,
        folder: &Folder,
        name: &OsStr,
        entry: &Entry,
    ) -> Result<Leftover, ItemError> {
        let key = self.copied.key(folder, name, entry);
        match self.copied.unchanged(&key, &entry.version) {
            None => return Ok(Leftover::Untouched),
            Some(false) => return Ok(Leftover::Stayed),
            Some(true) => {}
        }
        if !entry.is_folder() {
            return self.unlinked(folder, name, &key, entry);
        }
        let inside = match folder.child(name) {
            Ok(inside) => inside,
            Err(Errno::NOENT) => return Ok(Leftover::Gone),
            Err(error) => return Err(error.into()),
        };
        for child in inside.names()? {
            self.removed(&inside, &child)?;
        }
        left_by(rustix::fs::unlinkat(folder, name, AtFlags::REMOVEDIR))
    }

    fn unlinked(
        &mut self,
        folder: &Folder,
        name: &OsStr,
        key: &Key,
        checked: &Entry,
    ) -> Result<Leftover, ItemError> {
        let set_aside = SetAside {
            folder,
            name,
            aside: self.placer.aside_name(name),
        };
        self.work.journal_aside_folder(&folder.path);
        match rustix::fs::renameat_with(
            folder,
            name,
            folder,
            &set_aside.aside,
            RenameFlags::NOREPLACE,
        ) {
            Ok(()) => self.unlinked_aside(&set_aside, key, checked),
            Err(Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP) => {
                self.unlinked_by_name(folder, name, key, checked)
            }
            Err(Errno::NOENT) => Ok(Leftover::Gone),
            Err(Errno::EXIST | Errno::NAMETOOLONG) => Ok(Leftover::Stayed),
            Err(error) => Err(error.into()),
        }
    }

    fn unlinked_aside(
        &mut self,
        set_aside: &SetAside<'_>,
        key: &Key,
        checked: &Entry,
    ) -> Result<Leftover, ItemError> {
        let &SetAside {
            folder, ref aside, ..
        } = set_aside;
        let inode = match opened(folder, aside) {
            Ok(inode) => inode,
            Err(error) => {
                let why = format!("It couldn't be checked again before it was removed ({error})");
                return Ok(self.put_back(set_aside, &why));
            }
        };
        let unchanged = self
            .copied
            .look_up(&inode, "", AtFlags::EMPTY_PATH)
            .is_ok_and(|now| self.copied.same_one(checked, &now));
        if !unchanged {
            return Ok(self.put_back(set_aside, "It changed while it was being removed from here"));
        }
        match rustix::fs::unlinkat(folder, aside, AtFlags::empty()) {
            Ok(()) | Err(Errno::NOENT) => {}
            Err(error) => {
                self.put_back(
                    set_aside,
                    &format!("It couldn't be removed from here ({error})"),
                );
                return Err(error.into());
            }
        }
        self.copied.follow_other_names(&inode, key, checked);
        Ok(Leftover::Gone)
    }

    fn unlinked_by_name(
        &mut self,
        folder: &Folder,
        name: &OsStr,
        key: &Key,
        checked: &Entry,
    ) -> Result<Leftover, ItemError> {
        let inode = match opened(folder, name) {
            Ok(inode) => inode,
            Err(Errno::NOENT) => return Ok(Leftover::Gone),
            Err(error) => return Err(error.into()),
        };
        let leftover = left_by(rustix::fs::unlinkat(folder, name, AtFlags::empty()))?;
        self.copied.follow_other_names(&inode, key, checked);
        Ok(leftover)
    }

    fn put_back(&self, set_aside: &SetAside<'_>, why: &str) -> Leftover {
        let &SetAside {
            folder,
            name,
            ref aside,
        } = set_aside;
        let back =
            match rustix::fs::renameat_with(folder, aside, folder, name, RenameFlags::NOREPLACE) {
                Ok(()) => return Leftover::Stayed,
                Err(Errno::NOENT) => return Leftover::Gone,
                Err(Errno::EXIST) => self.placer.kept_both(folder, aside, folder, name),
                Err(error) => Err(error),
            };
        let (code, msg) = match back {
            Ok(kept) => (
                ProblemCode::KeptBoth,
                format!(
                    "{why}, and another file took its name; kept both, this one as {}",
                    kept.to_string_lossy()
                ),
            ),
            Err(error) => (
                ProblemCode::Failed,
                format!(
                    "{why}, and couldn't go back under its name; it is at {} ({error})",
                    folder.path_of(aside).display()
                ),
            ),
        };
        self.work.problem(&folder.path_of(name), code, msg);
        Leftover::Stayed
    }
}

struct SetAside<'folder> {
    folder: &'folder Folder,
    name: &'folder OsStr,
    aside: OsString,
}

fn opened(folder: &Folder, name: &OsStr) -> Result<OwnedFd, Errno> {
    let flags = OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    rustix::fs::openat(folder, name, flags, Mode::empty())
}

fn moment(seconds: i64, nanoseconds: u64) -> Moment {
    Moment {
        seconds,
        nanos: u32::try_from(nanoseconds).unwrap_or(u32::MAX),
    }
}

fn looked_moment(timestamp: StatxTimestamp) -> Moment {
    Moment {
        seconds: timestamp.tv_sec,
        nanos: timestamp.tv_nsec,
    }
}

fn left_by(removal: Result<(), Errno>) -> Result<Leftover, ItemError> {
    match removal {
        Ok(()) | Err(Errno::NOENT) => Ok(Leftover::Gone),
        Err(Errno::NOTEMPTY) => Ok(Leftover::Stayed),
        Err(error) => Err(error.into()),
    }
}
