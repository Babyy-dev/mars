use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::time::Instant;

use super::folders::PlaceFacts;
use super::listing::Listing;

const KEPT_FOLDERS: usize = 5;
const KEPT_ROWS: usize = 20_000;
pub(super) const FORGOTTEN_AFTER: Duration = Duration::from_mins(2);

struct LeftFolder {
    path: PathBuf,
    listing: Listing,
    facts: PlaceFacts,
    left_at: Instant,
}

#[derive(Default)]
pub(super) struct LeftFolders {
    oldest_first: Vec<LeftFolder>,
}

impl LeftFolders {
    pub(super) fn keep(&mut self, path: PathBuf, listing: Listing, facts: PlaceFacts) {
        self.oldest_first.retain(|left| left.path != path);
        if listing.entries.len() > KEPT_ROWS {
            return;
        }
        self.oldest_first.push(LeftFolder {
            path,
            listing,
            facts,
            left_at: Instant::now(),
        });
        while self.oldest_first.len() > KEPT_FOLDERS || self.rows() > KEPT_ROWS {
            self.oldest_first.remove(0);
        }
    }

    pub(super) fn take(&mut self, path: &Path) -> Option<(Listing, PlaceFacts)> {
        let at = self
            .oldest_first
            .iter()
            .position(|left| left.path == path)?;
        let left = self.oldest_first.remove(at);
        Some((left.listing, left.facts))
    }

    #[must_use]
    pub(super) fn forget_at(&self) -> Option<Instant> {
        self.oldest_first
            .first()
            .map(|left| left.left_at + FORGOTTEN_AFTER)
    }

    pub(super) fn forget_left_before(&mut self, now: Instant) -> usize {
        let rows_before = self.rows();
        self.oldest_first
            .retain(|left| left.left_at + FORGOTTEN_AFTER > now);
        rows_before - self.rows()
    }

    fn rows(&self) -> usize {
        self.oldest_first
            .iter()
            .map(|left| left.listing.entries.len())
            .sum()
    }
}
