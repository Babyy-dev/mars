use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::ops::ControlFlow;
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use rustix::fs::Mode;

use super::super::mime::{self, Kind, MimeDb};
use super::super::naming;
use super::super::trash::MountTable;
use super::rule::Rule;
use crate::modules::fileops::mounts;
use crate::util::jobs::StopFlag;
use crate::util::tree_walk::{self, Descend, Entry, Mounts, TreeVisitor};

pub(super) const MOST_INSIDE: usize = 10_000;
const COUNT_SHOWN_EVERY: Duration = Duration::from_millis(100);
const WINDOWS_NAMED: &[&str] = &["vfat", "msdos", "exfat", "ntfs", "ntfs3", "fuseblk"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EntryKind {
    File,
    Folder,
    Link,
}

impl EntryKind {
    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            EntryKind::File => "file",
            EntryKind::Folder => "folder",
            EntryKind::Link => "link",
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Item {
    pub path: PathBuf,
    pub name: OsString,
    pub shown_name: String,
    pub kind: EntryKind,
    pub regular: bool,
    pub file_kind: Kind,
    pub mime: String,
    pub modified_at: Option<Timestamp>,
    pub modified: Option<DateTime>,
    pub size: u64,
    pub folder: PathBuf,
    pub folder_name: OsString,
    pub under: String,
}

#[derive(Debug, Default)]
pub(super) struct FolderRules {
    pub folds_case: bool,
    pub windows_names: bool,
    pub others: HashSet<OsString>,
}

pub(super) struct Batch {
    pub items: Vec<Item>,
    pub folders: HashMap<PathBuf, FolderRules>,
    pub inside: Option<usize>,
    pub capped: bool,
}

pub(super) enum NotGathered {
    Stopped,
    InsideAnArchive,
}

pub(super) struct Gathering<'run> {
    pub mime: &'run MimeDb,
    pub stop: &'run StopFlag,
    pub counted: &'run mut dyn FnMut(usize),
}

struct Reading<'run> {
    mime: &'run MimeDb,
    zone: TimeZone,
}

impl Item {
    fn read(path: &Path, under: String, reading: &Reading<'_>) -> io::Result<Item> {
        let metadata = fs::symlink_metadata(path)?;
        let file_type = metadata.file_type();
        let kind = if file_type.is_dir() {
            EntryKind::Folder
        } else if file_type.is_symlink() {
            EntryKind::Link
        } else {
            EntryKind::File
        };
        let name = path.file_name().unwrap_or_default().to_os_string();
        let shown_name = name.to_string_lossy().into_owned();
        let mime = match kind {
            EntryKind::Folder => mime::FOLDER.to_owned(),
            EntryKind::File | EntryKind::Link => reading.mime.by_name(&shown_name).to_owned(),
        };
        let modified_at = metadata
            .modified()
            .ok()
            .and_then(|moment| Timestamp::try_from(moment).ok());
        let folder = path.parent().unwrap_or(path).to_path_buf();
        Ok(Item {
            path: path.to_path_buf(),
            name,
            shown_name,
            kind,
            regular: file_type.is_file(),
            file_kind: reading.mime.kind(&mime),
            mime,
            modified_at,
            modified: modified_at.map(|moment| moment.to_zoned(reading.zone.clone()).datetime()),
            size: metadata.len(),
            folder_name: folder.file_name().unwrap_or_default().to_os_string(),
            folder,
            under,
        })
    }

    #[must_use]
    pub(super) fn is_regular(&self, kind: Kind) -> bool {
        self.regular && self.file_kind == kind
    }
}

impl FolderRules {
    fn read(folder: &Path, table: &MountTable, ours: &HashSet<&OsStr>) -> FolderRules {
        let file_system = table
            .mount_inside(folder)
            .map_or("", |mount| mount.file_system.as_str());
        let mut rules = FolderRules {
            folds_case: mounts::folds_case(file_system),
            windows_names: WINDOWS_NAMED.contains(&file_system),
            others: HashSet::new(),
        };
        let names = fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.file_name());
        for name in names.filter(|name| !ours.contains(&name.as_os_str())) {
            let key = rules.key(&name).into_owned();
            rules.others.insert(key);
        }
        rules
    }

    #[must_use]
    pub(super) fn key<'name>(&self, name: &'name OsStr) -> Cow<'name, OsStr> {
        if self.folds_case {
            Cow::Owned(OsString::from(name.to_string_lossy().to_lowercase()))
        } else {
            Cow::Borrowed(name)
        }
    }
}

impl Batch {
    pub(super) fn gathered(
        paths: &[PathBuf],
        rule: &Rule,
        gathering: &mut Gathering<'_>,
    ) -> Result<Batch, NotGathered> {
        let reading = Reading {
            mime: gathering.mime,
            zone: TimeZone::system(),
        };
        let mut inside = Inside {
            hidden: rule.hidden,
            added: 0,
            capped: false,
        };
        let mut seen = HashSet::new();
        let mut items = Vec::new();
        for item in chosen_items(paths, &reading, gathering.stop)? {
            let contents = if rule.inside && item.kind == EntryKind::Folder {
                inside.contents_of(&item.path, &reading, gathering)?
            } else {
                Vec::new()
            };
            for found in std::iter::once(item).chain(contents) {
                if seen.insert(found.path.clone()) {
                    items.push(found);
                }
            }
        }
        if rule.inside {
            (gathering.counted)(inside.added);
        }
        let folders = folder_rules(&items);
        Ok(Batch {
            items,
            folders,
            inside: rule.inside.then_some(inside.added),
            capped: inside.capped,
        })
    }

    #[must_use]
    pub(super) fn rules_of(&self, item: &Item) -> &FolderRules {
        self.folders
            .get(&item.folder)
            .expect("every item's folder has its rules read with the batch")
    }
}

fn chosen_items(
    paths: &[PathBuf],
    reading: &Reading<'_>,
    stop: &StopFlag,
) -> Result<Vec<Item>, NotGathered> {
    let mut items = Vec::with_capacity(paths.len());
    for path in paths {
        if stop.is_set() {
            return Err(NotGathered::Stopped);
        }
        match Item::read(path, String::new(), reading) {
            Ok(item) => items.push(item),
            Err(error) if error.kind() == io::ErrorKind::NotADirectory => {
                return Err(NotGathered::InsideAnArchive);
            }
            Err(_) => {}
        }
    }
    Ok(items)
}

fn folder_rules(items: &[Item]) -> HashMap<PathBuf, FolderRules> {
    let table = MountTable::read();
    let mut ours: HashMap<&Path, HashSet<&OsStr>> = HashMap::new();
    for item in items {
        ours.entry(item.folder.as_path())
            .or_default()
            .insert(item.path.file_name().unwrap_or_default());
    }
    ours.into_iter()
        .map(|(folder, names)| {
            (
                folder.to_path_buf(),
                FolderRules::read(folder, &table, &names),
            )
        })
        .collect()
}

struct Inside {
    hidden: bool,
    added: usize,
    capped: bool,
}

impl Inside {
    fn contents_of(
        &mut self,
        folder: &Path,
        reading: &Reading<'_>,
        gathering: &mut Gathering<'_>,
    ) -> Result<Vec<Item>, NotGathered> {
        if self.capped {
            return Ok(Vec::new());
        }
        let Ok(opened) = rustix::fs::open(folder, tree_walk::FOLDER_FLAGS, Mode::empty()) else {
            return Ok(Vec::new());
        };
        let mut collecting = Collecting {
            hidden: self.hidden,
            room: MOST_INSIDE - self.added,
            counted_before: self.added,
            found: Vec::new(),
            stop: gathering.stop,
            counted: &mut *gathering.counted,
            shown_at: Instant::now(),
        };
        let walked = tree_walk::walk_inside(
            opened.as_fd(),
            folder,
            Mounts::StayOnDevice,
            &mut collecting,
        );
        let mut found = collecting.found;
        match walked {
            ControlFlow::Break(WalkStop::Stopped) => return Err(NotGathered::Stopped),
            ControlFlow::Break(WalkStop::Full) => self.capped = true,
            ControlFlow::Continue(()) => {}
        }
        self.added += found.len();
        found.sort_by(|left, right| walked_order(left, right));
        let top = folder.parent().unwrap_or(folder);
        Ok(found
            .iter()
            .filter_map(|path| Item::read(path, under(top, path), reading).ok())
            .collect())
    }
}

fn under(top: &Path, path: &Path) -> String {
    let folder = path.parent().unwrap_or(path);
    let relative = folder.strip_prefix(top).unwrap_or(folder);
    format!("{}/", relative.to_string_lossy())
}

fn walked_order(left: &Path, right: &Path) -> Ordering {
    let mut left_parts = left.iter();
    let mut right_parts = right.iter();
    loop {
        match (left_parts.next(), right_parts.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(left_part), Some(right_part)) => {
                let order = naming::natural_order(
                    &left_part.to_string_lossy(),
                    &right_part.to_string_lossy(),
                )
                .then_with(|| left_part.cmp(right_part));
                if order != Ordering::Equal {
                    return order;
                }
            }
        }
    }
}

enum WalkStop {
    Stopped,
    Full,
}

struct Collecting<'walk, 'call> {
    hidden: bool,
    room: usize,
    counted_before: usize,
    found: Vec<PathBuf>,
    stop: &'walk StopFlag,
    counted: &'walk mut (dyn FnMut(usize) + 'call),
    shown_at: Instant,
}

impl TreeVisitor for Collecting<'_, '_> {
    type Stop = WalkStop;

    fn entered(&mut self, entry: &Entry<'_>) -> ControlFlow<WalkStop, Descend> {
        if self.stop.is_set() {
            return ControlFlow::Break(WalkStop::Stopped);
        }
        let hidden = entry.name.to_bytes().starts_with(b".");
        if (hidden && !self.hidden) || entry.on_other_device {
            return ControlFlow::Continue(Descend::Past);
        }
        if self.found.len() == self.room {
            return ControlFlow::Break(WalkStop::Full);
        }
        self.found.push(entry.path());
        if self.shown_at.elapsed() >= COUNT_SHOWN_EVERY {
            self.shown_at = Instant::now();
            (self.counted)(self.counted_before + self.found.len());
        }
        ControlFlow::Continue(Descend::Into)
    }

    fn unreadable(&mut self, _path: &Path) {}
}
