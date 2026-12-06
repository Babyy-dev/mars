use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use super::batch::Batch;
use super::facts::FactCache;
use super::namer::{Named, Namer};
use crate::util::jobs::StopFlag;

const SHOWN_EVERY: Duration = Duration::from_millis(100);

pub(super) struct NamingAll<'run> {
    pub batch: &'run Batch,
    pub namer: &'run Namer,
    pub facts: &'run FactCache,
}

impl NamingAll<'_> {
    pub(super) fn named(
        &self,
        stop: &StopFlag,
        shown: &mut dyn FnMut(&[Named]),
    ) -> Option<Vec<Named>> {
        let per_folder = self.namer.rule().per_folder;
        let needs = self.namer.needs();
        let mut taken_numbers: HashMap<&Path, i64> = HashMap::new();
        let mut named = Vec::with_capacity(self.batch.items.len());
        let mut shown_at = Instant::now();
        for item in &self.batch.items {
            if stop.is_set() {
                return None;
            }
            let counter = if per_folder {
                item.folder.as_path()
            } else {
                Path::new("")
            };
            let index = taken_numbers.get(counter).copied().unwrap_or_default();
            let facts = self.facts.facts_of(item, needs);
            let row = self.namer.named(item, index, &facts);
            if row.takes_part() {
                taken_numbers.insert(counter, index + 1);
            }
            named.push(row);
            if shown_at.elapsed() >= SHOWN_EVERY {
                shown_at = Instant::now();
                shown(&named);
            }
        }
        Some(named)
    }
}
