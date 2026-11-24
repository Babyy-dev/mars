use std::ffi::OsStr;
use std::ops::ControlFlow;
use std::os::fd::AsFd;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::walking::Folder;
use crate::util::fingerprint::Fingerprint;
use crate::util::tree_walk::{Descend, Entry, Mounts, TreeVisitor, walk_inside};
use crate::util::wire_path::StoredPath;

const MOST_LISTED: usize = 20_000;
const MOST_LISTED_BYTES: usize = 8 << 20;

type Listed = (StoredPath, Fingerprint);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Room {
    pub entries: usize,
    pub encoded_bytes: usize,
}

impl Room {
    pub(super) const FULL: Room = Room {
        entries: MOST_LISTED,
        encoded_bytes: MOST_LISTED_BYTES,
    };

    fn takes(&mut self, entry: &Listed) -> bool {
        let bytes = serde_json::to_vec(entry).map_or(usize::MAX, |encoded| encoded.len());
        if self.entries == 0 || self.encoded_bytes < bytes {
            return false;
        }
        self.entries -= 1;
        self.encoded_bytes -= bytes;
        true
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) enum Contents {
    #[default]
    Unlisted,
    TooMany,
    Listed(Manifest),
}

impl Contents {
    pub(super) fn listed(top: &Folder, print: Fingerprint, room: &mut Room) -> Contents {
        let mut lister = Lister {
            entries: Vec::new(),
            room: *room,
        };
        if walk_inside(
            top.as_fd(),
            Path::new(""),
            Mounts::StayOnDevice,
            &mut lister,
        )
        .is_break()
        {
            return Contents::TooMany;
        }
        *room = lister.room;
        Contents::Listed(Manifest::new(print, lister.entries))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Manifest {
    entries: Vec<Listed>,
}

impl Manifest {
    fn new(top: Fingerprint, mut entries: Vec<Listed>) -> Manifest {
        entries.push((StoredPath::from(Path::new("")), top));
        entries.sort_by(|(one, _), (other, _)| one.as_bytes().cmp(other.as_bytes()));
        Manifest { entries }
    }

    #[must_use]
    pub(super) fn of_item(top: Fingerprint, contents: &Contents) -> Option<Manifest> {
        match contents {
            Contents::Listed(made) => Some(made.clone()),
            Contents::Unlisted if !top.is_folder() => Some(Manifest::new(top, Vec::new())),
            Contents::Unlisted | Contents::TooMany => None,
        }
    }

    #[must_use]
    pub(super) fn still_as_made(&self, relative: &Path, now: &Fingerprint) -> bool {
        let wanted = relative.as_os_str().as_bytes();
        let Ok(at) = self
            .entries
            .binary_search_by(|(path, _)| path.as_bytes().cmp(wanted))
        else {
            return false;
        };
        let made = &self.entries[at].1;
        if made.is_folder() {
            return now.is_folder() && made.same_item(now);
        }
        made.untouched(now)
    }
}

struct Lister {
    entries: Vec<Listed>,
    room: Room,
}

impl TreeVisitor for Lister {
    type Stop = ();

    fn entered(&mut self, entry: &Entry<'_>) -> ControlFlow<(), Descend> {
        if entry.on_other_device {
            return ControlFlow::Continue(Descend::Past);
        }
        let name = OsStr::from_bytes(entry.name.to_bytes());
        let Ok(print) = Fingerprint::read_at(entry.folder, name) else {
            return ControlFlow::Continue(Descend::Past);
        };
        let listed = (StoredPath::from(entry.path().as_path()), print);
        if !self.room.takes(&listed) {
            return ControlFlow::Break(());
        }
        self.entries.push(listed);
        ControlFlow::Continue(Descend::Into)
    }

    fn unreadable(&mut self, _path: &Path) {}
}
