use std::cmp::Ordering;
use std::str::FromStr;

use jiff::Timestamp;

use super::super::files::order::Order;
use super::items::Item;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TrashOrder {
    Deleted { descending: bool, ties: Order },
    Files(Order),
}

impl FromStr for TrashOrder {
    type Err = ();

    fn from_str(text: &str) -> Result<TrashOrder, ()> {
        let descending = match text {
            "deleted" => false,
            "deleted-desc" => true,
            _ => return text.parse().map(TrashOrder::Files),
        };
        Ok(TrashOrder::Deleted {
            descending,
            ties: "name".parse()?,
        })
    }
}

impl TrashOrder {
    #[must_use]
    pub(super) fn compare(self, a: &Item, b: &Item) -> Ordering {
        match self {
            TrashOrder::Files(order) => order.compare(&a.entry, &b.entry),
            TrashOrder::Deleted { descending, ties } => {
                let by_date = deleted_of(a).cmp(&deleted_of(b));
                let by_date = if descending {
                    by_date.reverse()
                } else {
                    by_date
                };
                by_date.then_with(|| ties.compare(&a.entry, &b.entry))
            }
        }
    }
}

fn deleted_of(item: &Item) -> Option<Timestamp> {
    item.info.as_ref().and_then(|info| info.deleted)
}
