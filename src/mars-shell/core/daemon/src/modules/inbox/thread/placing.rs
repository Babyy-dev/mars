use super::super::look::{self, int, text};
use super::albums::groups;
use super::{Bubble, Item, Msg, Thread};
use crate::util::py;

const RUN_WITHIN_SECONDS: i64 = 300;

pub(super) struct Placing {
    new_day: bool,
    run: bool,
    album_head: Option<String>,
}

impl Thread {
    pub(super) fn day_start(&self, t: i64) -> i64 {
        look::day_start(t, &self.tz)
    }

    pub(super) fn at(&self, id: &str) -> Option<usize> {
        self.items
            .iter()
            .position(|x| matches!(x, Item::Msg(m) if m == id))
    }

    fn put(&mut self, item: Item, before: Option<&Item>) {
        match before.and_then(|b| self.items.iter().position(|x| x == b)) {
            Some(i) => self.items.insert(i, item),
            None => self.items.push(item),
        }
    }

    pub(super) fn place(&mut self, m: Msg, previous: Option<&Msg>, before: Option<&Item>) {
        let placing = self.placing(&m, previous);
        self.put_bubble(m, placing, before);
    }

    pub(super) fn placing(&self, m: &Msg, previous: Option<&Msg>) -> Placing {
        let ts = int(m.get("ts"));
        let new_day =
            previous.is_none_or(|p| self.day_start(int(p.get("ts"))) != self.day_start(ts));
        let run = !new_day
            && previous.is_some_and(|p| {
                py::truthy_opt(p.get("me")) == py::truthy_opt(m.get("me"))
                    && p.get("sender") == m.get("sender")
                    && text(p, "origin") == text(m, "origin")
                    && ts - int(p.get("ts")) < RUN_WITHIN_SECONDS
            });
        let album_head = if run && groups(m) {
            self.album_head(previous, m)
        } else {
            None
        };
        Placing {
            new_day,
            run,
            album_head,
        }
    }

    pub(super) fn put_bubble(&mut self, m: Msg, placing: Placing, before: Option<&Item>) {
        let Placing {
            new_day,
            run,
            album_head,
        } = placing;
        if new_day {
            self.days += 1;
            self.put(
                Item::Day {
                    n: self.days,
                    ts: int(m.get("ts")),
                },
                before,
            );
        }
        let id = text(&m, "id").to_string();
        self.mades += 1;
        let shown = self.shown_fields(&m);
        self.bubbles.insert(
            id.clone(),
            Bubble {
                msg: m,
                shown,
                run,
                album_head: None,
                album_members: None,
                made: self.mades,
                shown_first_as: None,
                own_files: Msg::new(),
            },
        );
        match album_head {
            Some(head) => self.join(&head, &id),
            None => self.put(Item::Msg(id.clone()), before),
        }
        self.want(&id);
    }
}
