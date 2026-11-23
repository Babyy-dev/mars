use std::collections::HashSet;
use std::ops::ControlFlow;
use std::os::fd::AsFd;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use rustix::fs::{Mode, Stat};

use crate::util::jobs::StopFlag;
use crate::util::tree_walk::{
    Descend, Entry, FOLDER_FLAGS, Mounts, TreeVisitor, is_folder, same_entry, walk_inside,
};

const MOST_DEPTH: usize = 256;
const BLOCK_BYTES: u64 = 512;

#[derive(Default)]
pub(super) struct Counts {
    bytes: AtomicU64,
    on_disk: AtomicU64,
    files: AtomicU64,
    folders: AtomicU64,
    unreadable: AtomicU64,
    other_mounts: AtomicU64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Totals {
    pub bytes: u64,
    pub on_disk: u64,
    pub files: u64,
    pub folders: u64,
    pub unreadable: u64,
    pub other_mounts: u64,
}

impl Counts {
    #[must_use]
    pub(super) fn totals(&self) -> Totals {
        let read = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
        Totals {
            bytes: read(&self.bytes),
            on_disk: read(&self.on_disk),
            files: read(&self.files),
            folders: read(&self.folders),
            unreadable: read(&self.unreadable),
            other_mounts: read(&self.other_mounts),
        }
    }

    fn add(counter: &AtomicU64, amount: u64) {
        counter.fetch_add(amount, Ordering::Relaxed);
    }
}

impl Totals {
    #[must_use]
    pub(super) fn entries(&self) -> u64 {
        self.files + self.folders + self.unreadable + self.other_mounts
    }
}

pub(super) fn walk(roots: &[&Path], counts: &Counts, stop: &StopFlag) {
    let mut sizer = Sizer::new(counts, stop);
    for root in roots {
        if stop.is_set() || sizer.root(root).is_break() {
            return;
        }
    }
}

pub(super) struct Sizer<'run> {
    counts: &'run Counts,
    stop: &'run StopFlag,
    linked: HashSet<(u64, u64)>,
}

fn disk_bytes(stat: &Stat) -> u64 {
    u64::try_from(stat.st_blocks).unwrap_or_default() * BLOCK_BYTES
}

impl<'run> Sizer<'run> {
    #[must_use]
    pub(super) fn new(counts: &'run Counts, stop: &'run StopFlag) -> Sizer<'run> {
        Sizer {
            counts,
            stop,
            linked: HashSet::new(),
        }
    }

    fn root(&mut self, path: &Path) -> ControlFlow<()> {
        let Ok(stat) = rustix::fs::lstat(path) else {
            self.unreadable(path);
            return ControlFlow::Continue(());
        };
        if !is_folder(&stat) {
            self.leaf(&stat);
            return ControlFlow::Continue(());
        }
        Counts::add(&self.counts.on_disk, disk_bytes(&stat));
        match rustix::fs::open(path, FOLDER_FLAGS, Mode::empty()) {
            Ok(fd) if same_entry(&fd, &stat) => {
                walk_inside(fd.as_fd(), path, Mounts::StayOnDevice, self)
            }
            _ => {
                self.unreadable(path);
                ControlFlow::Continue(())
            }
        }
    }

    fn leaf(&mut self, stat: &Stat) {
        if stat.st_nlink > 1 && !self.linked.insert((stat.st_dev, stat.st_ino)) {
            return;
        }
        Counts::add(&self.counts.files, 1);
        Counts::add(
            &self.counts.bytes,
            u64::try_from(stat.st_size).unwrap_or_default(),
        );
        Counts::add(&self.counts.on_disk, disk_bytes(stat));
    }

    fn subfolder(&mut self, entry: &Entry<'_>) -> Descend {
        if entry.on_other_device {
            Counts::add(&self.counts.other_mounts, 1);
            return Descend::Past;
        }
        Counts::add(&self.counts.folders, 1);
        Counts::add(&self.counts.on_disk, disk_bytes(entry.stat));
        if entry.depth >= MOST_DEPTH {
            self.unreadable(&entry.path());
            return Descend::Past;
        }
        Descend::Into
    }
}

impl TreeVisitor for Sizer<'_> {
    type Stop = ();

    fn entered(&mut self, entry: &Entry<'_>) -> ControlFlow<(), Descend> {
        if self.stop.is_set() {
            return ControlFlow::Break(());
        }
        if entry.is_folder() {
            return ControlFlow::Continue(self.subfolder(entry));
        }
        self.leaf(entry.stat);
        ControlFlow::Continue(Descend::Past)
    }

    fn unreadable(&mut self, _path: &Path) {
        Counts::add(&self.counts.unreadable, 1);
    }
}
