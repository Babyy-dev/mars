use super::msg::{drawn_map, kind};
use super::{Call, Msg, Thread};
use crate::util::py;

const FETCHES_AT_ONCE: usize = 2;
const PICTURES: [&str; 3] = ["image", "video", "sticker"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) enum FetchFor {
    Showing,
    Copying,
    Saving,
}

impl FetchFor {
    pub(super) fn stamp(self) -> &'static str {
        match self {
            FetchFor::Showing => "Fetching…",
            FetchFor::Copying => "Copying…",
            FetchFor::Saving => "Saving…",
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct AskedFetch {
    percent: i64,
    pub(super) asked_for: FetchFor,
}

impl AskedFetch {
    pub(super) fn share(&self) -> f64 {
        self.percent as f64 / 100.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum Fetched {
    Shown,
    ToOpen,
    Kept,
}

fn needs_fetching(m: &Msg) -> bool {
    PICTURES.contains(&kind(m))
        && !py::truthy_opt(m.get("media"))
        && (matches!(kind(m), "image" | "sticker") || py::truthy_opt(m.get("gif")))
}

fn shows_fetched(m: &Msg) -> bool {
    PICTURES.contains(&kind(m)) || matches!(kind(m), "voice" | "audio")
}

impl Thread {
    pub(super) fn want(&mut self, id: &str) {
        let Some(b) = self.bubbles.get(id) else {
            return;
        };
        if let Some((latitude, longitude)) = drawn_map(&b.msg) {
            self.calls.push(Call::MapTiles {
                latitude,
                longitude,
            });
        }
        if needs_fetching(&b.msg)
            && !self.to_fetch.iter().any(|x| x == id)
            && !self.unfetchable.contains(id)
        {
            self.to_fetch.push(id.to_string());
            self.fetch_next();
        }
    }

    fn fetch_next(&mut self) {
        while self.fetching < FETCHES_AT_ONCE {
            let Some(id) = self.to_fetch.pop() else { break };
            if let Some(b) = self.bubbles.get(&id).filter(|b| needs_fetching(&b.msg)) {
                let made = b.made;
                self.fetching += 1;
                self.calls.push(Call::Media {
                    serial: self.serial,
                    id,
                    made,
                });
            }
        }
    }

    pub(in super::super) fn fetched(
        &mut self,
        serial: u64,
        id: &str,
        made: u64,
        path: Option<String>,
    ) {
        if serial != self.serial {
            return;
        }
        self.fetching = self.fetching.saturating_sub(1);
        self.fetch_next();
        let Some(path) = path.filter(|p| !p.is_empty()) else {
            self.unfetchable.insert(id.to_string());
            return;
        };
        let Some(b) = self.bubbles.get(id).filter(|b| b.made == made) else {
            return;
        };
        if shows_fetched(&b.msg) {
            let mut m = b.msg.clone();
            m.insert("media".into(), path.into());
            self.redo(id, m);
        }
    }

    pub(in super::super) fn fetch_asked(&mut self, id: &str, asked_for: FetchFor) -> Option<u64> {
        let made = self.bubbles.get(id)?.made;
        let asked = self
            .asked_fetches
            .entry(id.to_string())
            .or_insert_with(|| AskedFetch {
                percent: 0,
                asked_for,
            });
        asked.asked_for = asked.asked_for.max(asked_for);
        Some(made)
    }

    pub(in super::super) fn saving(&mut self, id: &str) -> bool {
        let Some(asked) = self.asked_fetches.get_mut(id) else {
            return false;
        };
        asked.asked_for = FetchFor::Saving;
        true
    }

    pub(in super::super) fn progress(&mut self, id: &str, done: i64, total: i64) -> bool {
        let Some(asked) = self.asked_fetches.get_mut(id) else {
            return false;
        };
        if total <= 0 {
            return false;
        }
        let share = (done as f64 / total as f64).min(1.0);
        let percent = py::round(share * 100.0);
        if percent == asked.percent {
            return false;
        }
        asked.percent = percent;
        true
    }

    pub(in super::super) fn fetch_answered(&mut self, id: &str, made: u64, path: &str) -> Fetched {
        self.asked_fetches.remove(id);
        let Some(b) = self.bubbles.get(id) else {
            return Fetched::Kept;
        };
        if path.is_empty() {
            return Fetched::Kept;
        }
        if !shows_fetched(&b.msg) {
            return Fetched::ToOpen;
        }
        if b.made == made {
            let mut m = b.msg.clone();
            m.insert("media".into(), path.into());
            self.redo(id, m);
        }
        Fetched::Shown
    }
}

#[cfg(test)]
mod tests {
    use jiff::tz::TimeZone;
    use serde_json::{Value, json};

    use super::super::super::places::Maps;
    use super::super::{Msg, PageKind, Thread};
    use super::{FetchFor, Fetched};

    fn photo() -> Msg {
        json!({"id": "p1", "sender": "a@x", "name": "A", "me": false, "ts": 1_794_729_000,
               "kind": "image", "text": "Photo: the view", "media": ""})
        .as_object()
        .unwrap()
        .clone()
    }

    fn row(t: &Thread) -> Value {
        let maps = Maps::new();
        t.rows(1_794_729_600, &maps, None)
            .into_iter()
            .find(|r| r["id"] == "p1")
            .unwrap()
    }

    #[test]
    fn an_asked_fetch_says_so_counts_up_and_shows_the_file() {
        let mut t = Thread::new(
            json!({"id": "a@x"}).as_object().unwrap().clone(),
            TimeZone::UTC,
        );
        t.open();
        t.page(t.serial, vec![photo()], PageKind::Opening);
        let made = t.fetch_asked("p1", FetchFor::Showing).unwrap();
        assert_eq!(
            (
                row(&t)["stamp"].clone(),
                row(&t)["progress"].clone(),
                row(&t)["fetching"].clone()
            ),
            (json!("Fetching…"), json!(0.0), json!(true))
        );
        assert!(!t.progress("p1", 1, 0));
        assert!(t.progress("p1", 125, 1000));
        assert!(!t.progress("p1", 124, 1000));
        assert_eq!(row(&t)["progress"], 0.12);
        assert_eq!(
            t.fetch_answered("p1", made, "/tmp/view.jpg"),
            Fetched::Shown
        );
        let shown = row(&t);
        assert_eq!(
            (shown["stamp"].clone(), shown["media"].clone()),
            (json!("07:50"), json!("/tmp/view.jpg"))
        );
        assert_eq!((shown.get("progress"), shown.get("fetching")), (None, None));
        assert_eq!(shown["caption"], "the view");
        assert!(!t.progress("p1", 5, 10));
    }

    #[test]
    fn a_file_counts_up_while_it_downloads() {
        let mut t = Thread::new(
            json!({"id": "a@x"}).as_object().unwrap().clone(),
            TimeZone::UTC,
        );
        t.open();
        let mut file = photo();
        file.insert("kind".into(), "document".into());
        t.page(t.serial, vec![file], PageKind::Opening);
        t.fetch_asked("p1", FetchFor::Saving).unwrap();
        assert!(t.progress("p1", 300, 1000));
        assert_eq!(row(&t)["progress"], 0.3);
    }

    #[test]
    fn a_fetch_asked_again_keeps_its_count_and_says_the_bigger_reason() {
        let mut t = Thread::new(
            json!({"id": "a@x"}).as_object().unwrap().clone(),
            TimeZone::UTC,
        );
        t.open();
        t.page(t.serial, vec![photo()], PageKind::Opening);
        t.fetch_asked("p1", FetchFor::Copying).unwrap();
        assert!(t.progress("p1", 740, 1000));
        t.fetch_asked("p1", FetchFor::Showing).unwrap();
        assert_eq!(
            (row(&t)["stamp"].clone(), row(&t)["progress"].clone()),
            (json!("Copying…"), json!(0.74))
        );
        assert!(t.saving("p1"));
        assert_eq!(row(&t)["stamp"], "Saving…");
        assert!(!t.saving("p2"));
    }
}
