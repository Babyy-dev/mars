use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::ops::Deref;

use serde_json::{Value, json};

use super::filter::RowFilter;
use super::folders::{FolderView, Publishing};
use super::listing::{Entry, Listing};
use crate::hub::RowEdit;
use crate::util::arrivals::{self, Arrival};

const MOST_EDITS: usize = 256;

pub(super) struct ShownRows {
    filter: RowFilter,
    keys: Vec<OsString>,
}

impl ShownRows {
    #[must_use]
    pub(super) fn len(&self) -> usize {
        self.keys.len()
    }
}

pub(super) struct Shaping<'parts> {
    view: &'parts FolderView,
    listing: &'parts Listing,
    arrivals: &'parts [Arrival],
    filter: RowFilter,
    special_first: bool,
    pub with: &'parts Publishing<'parts>,
}

enum ShownEntry<'listing> {
    Plain(&'listing Entry),
    Renamed(Entry),
}

impl Deref for ShownEntry<'_> {
    type Target = Entry;

    fn deref(&self) -> &Entry {
        match self {
            ShownEntry::Plain(entry) => entry,
            ShownEntry::Renamed(entry) => entry,
        }
    }
}

impl ShownEntry<'_> {
    fn is_arriving(&self) -> bool {
        matches!(self, ShownEntry::Renamed(_))
    }
}

type Placed<'listing> = (&'listing OsStr, ShownEntry<'listing>);

impl<'parts> Shaping<'parts> {
    #[must_use]
    pub(super) fn new(
        view: &'parts FolderView,
        listing: &'parts Listing,
        arrivals: &'parts [Arrival],
        with: &'parts Publishing<'parts>,
    ) -> Shaping<'parts> {
        Shaping {
            view,
            listing,
            arrivals,
            filter: (with.filter)(&view.filter),
            special_first: with.special.ranks_first(&view.path, view.order),
            with,
        }
    }

    #[must_use]
    pub(super) fn all(&self) -> (ShownRows, Vec<Value>) {
        let placed: Vec<Placed<'parts>> = self
            .listing
            .entries
            .iter()
            .filter_map(|(key, entry)| Some((key.as_os_str(), self.shown_entry(entry)?)))
            .collect();
        let mut shown: Vec<&Placed<'parts>> = placed.iter().collect();
        shown.sort_by(|a, b| self.compare(a, b));
        let rows = shown.iter().map(|(_, entry)| self.row(entry)).collect();
        let keys = shown.iter().map(|(key, _)| key.to_os_string()).collect();
        let shown = ShownRows {
            filter: self.filter.clone(),
            keys,
        };
        (shown, rows)
    }

    #[must_use]
    pub(super) fn edits(
        &self,
        shown: &mut ShownRows,
        touched: &BTreeSet<OsString>,
    ) -> Option<Vec<RowEdit>> {
        if touched.len() > MOST_EDITS || !shown.filter.is_same(&self.filter) {
            return None;
        }
        if touched.is_empty() {
            return Some(Vec::new());
        }
        let mut placed: Vec<Placed<'_>> = touched
            .iter()
            .filter_map(|key| Some((key.as_os_str(), self.shown(key)?)))
            .collect();
        placed.sort_by(|a, b| self.compare(a, b));
        let order = self.merged(&shown.keys, touched, &placed)?;
        let edits = Edits {
            shaping: self,
            touched,
            placed: &placed,
        }
        .between(&shown.keys, &order);
        let keys = order.iter().map(|key| key.to_os_string()).collect();
        shown.keys = keys;
        Some(edits)
    }

    #[must_use]
    pub(super) fn arriving_edits(&self, shown: &ShownRows) -> Vec<RowEdit> {
        self.arrivals
            .iter()
            .filter_map(|arrival| {
                let key = OsString::from(if arrival.merging {
                    arrival.name.clone()
                } else {
                    arrivals::part_name(&arrival.name, &arrival.job)
                });
                let at = shown.keys.iter().position(|shown| *shown == key)?;
                let row = self.row(&self.shown(&key)?);
                Some(RowEdit::Replace { at, row })
            })
            .collect()
    }

    fn merged<'keys>(
        &self,
        keys: &'keys [OsString],
        touched: &BTreeSet<OsString>,
        placed: &[Placed<'keys>],
    ) -> Option<Vec<&'keys OsStr>>
    where
        'parts: 'keys,
    {
        let rest: Vec<&OsStr> = keys
            .iter()
            .map(OsString::as_os_str)
            .filter(|key| !touched.contains(*key))
            .collect();
        let mut order = Vec::with_capacity(rest.len() + placed.len());
        let mut next = 0;
        for one in placed {
            let at = self.place_among(&rest, one)?;
            order.extend_from_slice(&rest[next..at]);
            order.push(one.0);
            next = at;
        }
        order.extend_from_slice(&rest[next..]);
        Some(order)
    }

    fn place_among(&self, sorted: &[&OsStr], one: &Placed<'_>) -> Option<usize> {
        let (mut low, mut high) = (0, sorted.len());
        while low < high {
            let middle = low + (high - low) / 2;
            let there = (sorted[middle], self.shown(sorted[middle])?);
            if self.compare(&there, one) == Ordering::Less {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        Some(low)
    }

    fn shown(&self, key: &OsStr) -> Option<ShownEntry<'parts>> {
        self.shown_entry(self.listing.entries.get(key)?)
    }

    fn shown_entry(&self, entry: &'parts Entry) -> Option<ShownEntry<'parts>> {
        match self.arriving_entry(entry) {
            Some(renamed) => Some(ShownEntry::Renamed(renamed)),
            None if self.view.hidden_shown || !entry.is_hidden() => Some(ShownEntry::Plain(entry)),
            None => None,
        }
    }

    fn compare(&self, a: &Placed<'_>, b: &Placed<'_>) -> Ordering {
        let special = self.with.special;
        let folder = &self.view.path;
        let plain = |entry: &Entry| self.special_first && special.is_plain(folder, entry);
        plain(&a.1)
            .cmp(&plain(&b.1))
            .then_with(|| self.view.order.compare(&a.1, &b.1))
            .then_with(|| a.1.is_arriving().cmp(&b.1.is_arriving()))
            .then_with(|| a.0.cmp(b.0))
    }

    fn row(&self, shown: &ShownEntry<'_>) -> Value {
        let mut row = shown.row(&self.view.path, self.filter.matches(shown, self.with.mime));
        let renamed = shown.is_arriving();
        row["arriving"] = arrival_field(shown, self.arrivals, renamed);
        self.with.special.mark(&mut row);
        row
    }

    fn arriving_entry(&self, entry: &Entry) -> Option<Entry> {
        let (name, job) = arrivals::arriving_name(&entry.name)?;
        let arrival = self
            .arrivals
            .iter()
            .find(|arrival| !arrival.merging && arrival.name == name && arrival.job == job)?;
        let mut renamed = entry.clone();
        renamed.name = name.to_string();
        renamed.file_name = OsString::from(name);
        if !entry.is_folder() {
            let mime = self.with.mime;
            let shown_mime = mime.by_name(name);
            renamed.kind = mime.kind(shown_mime);
            renamed.mime = shown_mime.to_string();
            renamed.size = Some(arrival.total);
            renamed.thumb = None;
        }
        Some(renamed)
    }
}

struct Edits<'run, 'parts> {
    shaping: &'run Shaping<'parts>,
    touched: &'run BTreeSet<OsString>,
    placed: &'run [Placed<'run>],
}

impl Edits<'_, '_> {
    fn between(&self, old: &[OsString], order: &[&OsStr]) -> Vec<RowEdit> {
        let entries: HashMap<&OsStr, &ShownEntry<'_>> = self
            .placed
            .iter()
            .map(|(key, entry)| (*key, entry))
            .collect();
        let mut edits = Vec::new();
        let mut now: Vec<&OsStr> = old.iter().map(OsString::as_os_str).collect();
        for at in (0..now.len()).rev() {
            if self.touched.contains(now[at]) && !entries.contains_key(now[at]) {
                now.remove(at);
                edits.push(RowEdit::Remove { at });
            }
        }
        let stayed: HashSet<&OsStr> = now
            .iter()
            .copied()
            .filter(|key| self.touched.contains(*key))
            .collect();
        let kept: Vec<&OsStr> = order
            .iter()
            .copied()
            .filter(|key| !self.touched.contains(*key) || stayed.contains(key))
            .collect();
        for (index, key) in kept.iter().enumerate() {
            if !stayed.contains(key) {
                continue;
            }
            let from = position(&now, key);
            now.remove(from);
            let to = index
                .checked_sub(1)
                .map_or(0, |before| position(&now, kept[before]) + 1);
            now.insert(to, key);
            if from != to {
                edits.push(RowEdit::Move { from, to });
            }
            edits.push(RowEdit::Replace {
                at: to,
                row: self.shaping.row(entries[key]),
            });
        }
        for (at, key) in order.iter().enumerate() {
            if self.touched.contains(*key) && !stayed.contains(key) {
                edits.push(RowEdit::Insert {
                    at,
                    row: self.shaping.row(entries[key]),
                });
            }
        }
        edits
    }
}

fn position(keys: &[&OsStr], key: &OsStr) -> usize {
    keys.iter()
        .position(|at| *at == key)
        .expect("every key placed so far is in the list")
}

fn arrival_field(entry: &Entry, arrivals: &[Arrival], renamed: bool) -> Value {
    arrivals
        .iter()
        .find(|arrival| {
            arrival.name == entry.name
                && arrival.merging != renamed
                && (renamed || entry.is_folder())
        })
        .map_or(
            Value::Null,
            |arrival| json!({"job": arrival.job, "fraction": arrival.fraction}),
        )
}

pub(super) fn arrival_keys(arrivals: &[Arrival]) -> impl Iterator<Item = OsString> + '_ {
    arrivals.iter().flat_map(|arrival| {
        [
            OsString::from(&arrival.name),
            OsString::from(arrivals::part_name(&arrival.name, &arrival.job)),
        ]
    })
}
