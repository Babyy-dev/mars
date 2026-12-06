use std::collections::{HashMap, HashSet};

use jiff::tz::TimeZone;

use super::super::look::{int, text};
use super::about::About;
use super::msg::kind;
use super::{Call, Item, Msg, PAGE, PageKind, Thread, Viewer};
use crate::util::py;

impl Thread {
    pub(in super::super) fn new(chat: Msg, tz: TimeZone) -> Thread {
        Thread {
            chat,
            parent: String::new(),
            head: None,
            account: String::new(),
            tz,
            serial: 0,
            items: Vec::new(),
            bubbles: HashMap::new(),
            first: None,
            last: None,
            more: false,
            loading: false,
            asked_phone: false,
            to_fetch: Vec::new(),
            fetching: 0,
            unfetchable: HashSet::new(),
            about: About::default(),
            pins: Vec::new(),
            viewer: Viewer {
                attended: true,
                at_bottom: true,
            },
            calls: Vec::new(),
            days: 0,
            mades: 0,
            expected: Vec::new(),
            sent_count: 0,
            asked_fetches: HashMap::new(),
        }
    }

    pub(in super::super) fn carry_over(&mut self, other: &Thread) {
        self.unfetchable.extend(other.unfetchable.iter().cloned());
        self.parent.clone_from(&other.parent);
        self.head.clone_from(&other.head);
    }

    pub(super) fn id(&self) -> &str {
        text(&self.chat, "id")
    }

    fn close(&mut self) {
        self.serial += 1;
        self.items.clear();
        self.bubbles.clear();
        self.to_fetch.clear();
        self.fetching = 0;
        self.first = None;
        self.last = None;
        self.more = false;
        self.loading = false;
        self.asked_phone = false;
        self.about.reset(false);
        self.pins.clear();
        self.expected.clear();
        self.asked_fetches.clear();
    }

    pub(in super::super) fn open(&mut self) {
        self.close();
        self.unread_from_head();
        self.about.reset(py::truthy_opt(self.chat.get("group")));
        self.viewer.at_bottom = true;
        self.loading = true;
        self.calls.push(Call::Messages {
            serial: self.serial,
            before: 0,
            kind: PageKind::Opening,
        });
        if !self.is_replies() {
            self.calls.push(Call::Pins {
                serial: self.serial,
            });
        }
        if self.viewer.attended {
            self.calls.push(Call::Viewing(true));
        }
    }

    pub(in super::super) fn page(&mut self, serial: u64, rows: Vec<Msg>, kind: PageKind) {
        if serial != self.serial {
            return;
        }
        self.loading = false;
        self.more = rows.len() >= PAGE as usize;
        let rows = if self.is_replies() {
            self.heads_taken(rows)
        } else {
            rows
        };
        if kind == PageKind::Opening {
            self.unread_from_head();
        }
        let asks_the_phone = !self.is_replies() && !self.asked_phone;
        if !self.more && asks_the_phone && (!rows.is_empty() || !self.bubbles.is_empty()) {
            self.asked_phone = true;
            self.calls.push(Call::MoreHistory);
        }
        match kind {
            PageKind::Opening => self.opening_page(rows),
            PageKind::Older => self.older_page(rows),
        }
    }

    fn opening_page(&mut self, rows: Vec<Msg>) {
        let unread_start = unread_start(&rows, int(self.chat.get("unread")));
        for m in rows {
            self.add(m);
        }
        if let Some(start) = unread_start {
            self.mark_unread_start(&start);
        }
        self.read();
    }

    fn older_page(&mut self, rows: Vec<Msg>) {
        let anchor = self.items.first().cloned();
        let was_first = self.first.take();
        let older: Vec<Msg> = rows
            .into_iter()
            .filter(|m| !self.bubbles.contains_key(text(m, "id")))
            .collect();
        let (Some(oldest), Some(newest)) = (older.first(), older.last()) else {
            self.more = false;
            self.first = was_first;
            return;
        };
        self.first = Some(oldest.clone());
        let newest_ts = int(newest.get("ts"));
        let mut previous_id: Option<String> = None;
        for m in older {
            let id = text(&m, "id").to_string();
            let previous = previous_id
                .as_deref()
                .and_then(|previous| self.bubbles.get(previous))
                .map(|bubble| &bubble.msg);
            let placing = self.placing(&m, previous);
            self.put_bubble(m, placing, anchor.as_ref());
            previous_id = Some(id);
        }
        if let (Some(was), Some(Item::Day { .. })) = (&was_first, &anchor)
            && self.day_start(int(was.get("ts"))) == self.day_start(newest_ts)
            && let Some(i) = self.items.iter().position(|x| Some(x) == anchor.as_ref())
        {
            self.items.remove(i);
        }
    }

    pub(in super::super) fn older(&mut self) -> bool {
        if !self.more || self.loading {
            return false;
        }
        let Some(first) = &self.first else {
            return false;
        };
        let before = int(first.get("ts"));
        self.loading = true;
        self.calls.push(Call::Messages {
            serial: self.serial,
            before,
            kind: PageKind::Older,
        });
        true
    }

    fn mark_unread_start(&mut self, start: &UnreadStart) {
        let Some(b) = self.bubbles.get(&start.id) else {
            return;
        };
        let shown = b.album_head.as_deref().unwrap_or(&start.id);
        if let Some(i) = self.at(shown) {
            self.items.insert(i, Item::Unread { count: start.count });
        }
    }

    pub(in super::super) fn read(&mut self) {
        if self.viewer.attended && self.viewer.at_bottom && py::truthy_opt(self.chat.get("unread"))
        {
            self.chat.insert("unread".into(), 0.into());
            self.calls.push(Call::MarkRead);
        }
    }
}

struct UnreadStart {
    id: String,
    count: usize,
}

fn unread_start(rows: &[Msg], unread: i64) -> Option<UnreadStart> {
    let theirs: Vec<&Msg> = rows
        .iter()
        .filter(|m| !py::truthy_opt(m.get("me")) && kind(m) != "notice")
        .collect();
    if unread <= 0 || theirs.is_empty() {
        return None;
    }
    let count = usize::try_from(unread).map_or(theirs.len(), |n| n.min(theirs.len()));
    Some(UnreadStart {
        id: text(theirs[theirs.len() - count], "id").to_string(),
        count,
    })
}
