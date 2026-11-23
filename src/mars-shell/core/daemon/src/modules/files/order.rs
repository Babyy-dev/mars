use std::cmp::Ordering;
use std::str::FromStr;

use super::listing::Entry;
use super::naming;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SortKey {
    Name,
    Modified,
    Size,
    Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Order {
    key: SortKey,
    descending: bool,
}

impl FromStr for Order {
    type Err = ();

    fn from_str(text: &str) -> Result<Order, ()> {
        let (key, descending) = match text.strip_suffix("-desc") {
            Some(key) => (key, true),
            None => (text, false),
        };
        let key = match key {
            "name" => SortKey::Name,
            "modified" => SortKey::Modified,
            "size" => SortKey::Size,
            "kind" => SortKey::Kind,
            _ => return Err(()),
        };
        Ok(Order { key, descending })
    }
}

impl Order {
    pub(super) fn sort(self, entries: &mut [&Entry]) {
        entries.sort_by(|a, b| self.compare(a, b));
    }

    #[must_use]
    pub(super) fn is_default(self) -> bool {
        self.key == SortKey::Name && !self.descending
    }

    #[must_use]
    pub(crate) fn compare(self, a: &Entry, b: &Entry) -> Ordering {
        b.is_folder()
            .cmp(&a.is_folder())
            .then_with(|| self.directed(self.by_key(a, b)))
            .then_with(|| naming::natural_order(&a.name, &b.name))
    }

    fn by_key(self, a: &Entry, b: &Entry) -> Ordering {
        match self.key {
            SortKey::Name => naming::natural_order(&a.name, &b.name),
            SortKey::Modified => a.modified.cmp(&b.modified),
            SortKey::Size => a.size.cmp(&b.size),
            SortKey::Kind => a.kind.cmp(&b.kind),
        }
    }

    fn directed(self, ordering: Ordering) -> Ordering {
        if self.descending {
            ordering.reverse()
        } else {
            ordering
        }
    }
}
