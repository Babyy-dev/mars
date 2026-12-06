use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io;

use serde_json::Value;
use tokio::task::AbortHandle;

use super::super::folder_read::{FolderRead, Part};
use super::super::listing::Listing;
use super::super::shown_rows;
use super::place_facts::PlaceFacts;
use crate::util::arrivals::Arrival;
use crate::util::jobs::StopFlag;

#[derive(Default)]
pub(super) struct Folder {
    pub(super) listing: Option<io::Result<Listing>>,
    pub(super) filling: bool,
    pub(super) gathering: Option<Listing>,
    pub(super) facts: PlaceFacts,
    pub(super) users: usize,
    pub(super) generation: u64,
    pub(super) reading: Option<Reading>,
    pub(super) helped: bool,
    pub(super) dirtied_while_reading: Dirty,
    pub(super) archive: Value,
    pub(super) arrivals: Vec<Arrival>,
    pub(super) touched: BTreeSet<OsString>,
}

impl Folder {
    pub(super) fn replace_listing(&mut self, listing: io::Result<Listing>) {
        if let (Some(Ok(was)), Ok(now)) = (&self.listing, &listing) {
            self.touched.extend(changed_names(was, now));
        }
        self.listing = Some(listing);
    }

    pub(super) fn take_part(&mut self, part: Part) -> Option<FolderRead> {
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

    pub(super) fn note_arrivals(&mut self, arrivals: Vec<Arrival>) {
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

pub(super) struct Reading {
    pub(super) task: AbortHandle,
    pub(super) stop: StopFlag,
}

impl Drop for Reading {
    fn drop(&mut self) {
        self.stop.set();
        self.task.abort();
    }
}

#[derive(Default)]
pub(super) struct Dirty {
    pub(super) names: BTreeSet<OsString>,
    pub(super) whole: bool,
}

impl Dirty {
    pub(super) fn is_empty(&self) -> bool {
        !self.whole && self.names.is_empty()
    }

    pub(super) fn merge(&mut self, other: Dirty) {
        self.whole |= other.whole;
        self.names.extend(other.names);
    }
}
