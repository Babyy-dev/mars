use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use jiff::tz::TimeZone;
use serde_json::{Map, Value, json};

use super::bubble::{self, FAILED, SENDING};
use super::look::{self, int, text};
use super::mail;
use super::places::Maps;
use super::{availability, elsewhere, replies_rows};
use crate::util::py;

pub(super) const PAGE: u32 = 40;
const RUN_WITHIN_SECONDS: i64 = 300;
const FETCHES_AT_ONCE: usize = 2;
const ACTIVITY_LASTS: Duration = Duration::from_secs(25);
const POLL_COUNTS: [&str; 3] = ["votes", "chosen", "voters"];
const PICTURES: [&str; 3] = ["image", "video", "sticker"];
const FETCHING: &str = "Fetching…";
const NOTHING_YET: &str = "0%";
const MAIL: &str = "mail";
const FIELDS_FOLLOWING_THE_CHAT: [&str; 3] = ["labels", "draft", "huddle"];

pub(super) type Msg = Map<String, Value>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PageKind {
    Opening,
    Older,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Call {
    Messages {
        serial: u64,
        before: i64,
        kind: PageKind,
    },
    Pins {
        serial: u64,
    },
    Viewing(bool),
    MoreHistory,
    MarkRead,
    Media {
        serial: u64,
        id: String,
        made: u64,
    },
    MapTiles {
        latitude: f64,
        longitude: f64,
    },
}

#[derive(Clone, Debug)]
struct Expected {
    id: String,
    sent_id: Option<String>,
}

#[derive(Clone, Debug)]
struct Bubble {
    msg: Msg,
    shown: Msg,
    run: bool,
    album_head: Option<String>,
    album_members: Option<Vec<String>>,
    made: u64,
    shown_first_as: Option<String>,
    own_files: Msg,
}

#[derive(Clone, Debug, PartialEq)]
enum Item {
    Day { n: u64, ts: i64 },
    Unread { count: usize },
    Msg(String),
}

struct Placing {
    new_day: bool,
    run: bool,
    album_head: Option<String>,
}

#[derive(Clone, Debug)]
struct AskedFetch {
    progress: Option<String>,
}

#[derive(Clone, Debug)]
struct Doing {
    who: String,
    what: String,
    until: Instant,
}

pub(super) struct Words {
    pub shown: String,
    pub as_sent: String,
    pub mentions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Outgoing {
    Text { preview: bool },
    Reply { in_chat: bool },
    File { path: String },
    ReplyFile { path: String, in_chat: bool },
    Mail { everyone: bool, files: Vec<String> },
}

pub(super) struct Unsent {
    pub words: Words,
    pub reply: String,
    pub outgoing: Outgoing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fetched {
    Shown,
    ToOpen,
    Kept,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Viewer {
    pub attended: bool,
    pub at_bottom: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Pin {
    pub id: String,
    pub line: String,
}

#[derive(Clone, Debug, Default)]
pub(super) struct About {
    doing: Vec<Doing>,
    presence: String,
    group: bool,
}

impl About {
    fn reset(&mut self, group: bool) {
        self.doing.clear();
        self.presence.clear();
        self.group = group;
    }

    pub(super) fn activity(&mut self, who: &str, what: &str, now: Instant) {
        self.doing.retain(|d| d.who != who);
        if !what.is_empty() {
            self.doing.push(Doing {
                who: who.to_string(),
                what: what.to_string(),
                until: now + ACTIVITY_LASTS,
            });
        }
    }

    fn said(&mut self, who: &str, now: Instant) {
        if self.doing.iter().any(|d| d.who == who) {
            self.activity(who, "", now);
        } else if self.doing.len() == 1 {
            self.doing.clear();
        }
    }

    pub(super) fn seen(&mut self, online: bool, at: i64, now: i64, tz: &TimeZone) {
        self.presence = if online {
            "online".into()
        } else if at != 0 {
            look::last_seen(at, now, tz)
        } else {
            String::new()
        };
    }

    pub(super) fn lapse(&mut self, now: Instant) -> bool {
        let n = self.doing.len();
        self.doing.retain(|d| d.until > now);
        n != self.doing.len()
    }

    pub(super) fn next_lapse(&self) -> Option<Instant> {
        self.doing.iter().map(|d| d.until).min()
    }

    fn text(&self) -> String {
        let Some(Doing { who, what, .. }) = self.doing.first() else {
            return self.presence.clone();
        };
        let doing = if what == "recording" {
            "recording a voice message…"
        } else {
            "typing…"
        };
        if self.group && !who.is_empty() {
            format!("{who} is {doing}")
        } else {
            doing.into()
        }
    }

    fn typing(&self) -> bool {
        self.doing.iter().any(|d| d.what == "typing")
    }
}

fn kind(m: &Msg) -> &str {
    m.get("kind").and_then(Value::as_str).unwrap_or("text")
}

pub(super) fn file_kind(path: &str) -> &'static str {
    let extension = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match extension.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "heic" | "heif" | "bmp" | "avif" => "image",
        "mp4" | "mov" | "webm" | "mkv" | "m4v" | "3gp" => "video",
        "mp3" | "ogg" | "opus" | "m4a" | "wav" | "flac" | "aac" => "audio",
        _ => "document",
    }
}

fn basename(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn file_label(path: &str) -> &str {
    match file_kind(path) {
        "image" => "Photo",
        "video" => "Video",
        "audio" => "Audio",
        _ => basename(path),
    }
}

fn expecting_file(mine: &mut Msg, path: &str) {
    let kind = file_kind(path);
    let caption = bubble::labelled(file_label(path), text(mine, "text"));
    mine.insert("kind".into(), kind.into());
    mine.insert("media".into(), path.into());
    mine.insert("text".into(), caption.into());
    if kind == "document" {
        mine.insert("title".into(), basename(path).into());
    }
}

fn groups(m: &Msg) -> bool {
    matches!(kind(m), "image" | "video")
        && !py::truthy_opt(m.get("gif"))
        && !py::truthy_opt(m.get("reactions"))
        && matches!(text(m, "text"), "" | "Photo" | "Video")
        && !text(m, "id").starts_with("sending-")
}

fn needs_fetching(m: &Msg) -> bool {
    PICTURES.contains(&kind(m))
        && !py::truthy_opt(m.get("media"))
        && (matches!(kind(m), "image" | "sticker") || py::truthy_opt(m.get("gif")))
}

fn same_but_poll_counts(left: &Msg, right: &Msg) -> bool {
    let not_a_count = |(key, _): &(&String, &Value)| !POLL_COUNTS.contains(&key.as_str());
    left.iter()
        .filter(not_a_count)
        .eq(right.iter().filter(not_a_count))
}

fn drawn_map(m: &Msg) -> Option<(f64, f64)> {
    let coordinate = |key: &str| m.get(key).and_then(Value::as_f64).unwrap_or(0.0);
    let (latitude, longitude) = (coordinate("latitude"), coordinate("longitude"));
    let somewhere = latitude != 0.0 || longitude != 0.0;
    (kind(m) == "location" && !py::truthy_opt(m.get("thumb")) && somewhere)
        .then_some((latitude, longitude))
}

fn shows_fetched(m: &Msg) -> bool {
    PICTURES.contains(&kind(m)) || matches!(kind(m), "voice" | "audio")
}

fn shown_of(chat: &Msg, account: &str, m: &Msg, tz: &TimeZone) -> Msg {
    let mut shown = bubble::shown_fields(m, py::truthy_opt(chat.get("group")), tz);
    if kind(chat) == MAIL {
        shown.insert("mail".into(), mail::mail(m, account, tz));
    }
    shown
}

fn strings(m: &Msg, key: &str) -> Vec<String> {
    m.get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Clone, Debug)]
pub(super) struct Thread {
    pub chat: Msg,
    pub parent: String,
    head: Option<Bubble>,
    pub account: String,
    pub tz: TimeZone,
    pub serial: u64,
    items: Vec<Item>,
    bubbles: HashMap<String, Bubble>,
    first: Option<Msg>,
    last: Option<Msg>,
    pub more: bool,
    pub loading: bool,
    pub asked_phone: bool,
    to_fetch: Vec<String>,
    fetching: usize,
    unfetchable: HashSet<String>,
    pub about: About,
    pub pins: Vec<Pin>,
    pub viewer: Viewer,
    pub calls: Vec<Call>,
    days: u64,
    mades: u64,
    expected: Vec<Expected>,
    sent_count: u64,
    asked_fetches: HashMap<String, AskedFetch>,
}

impl Thread {
    pub(super) fn new(chat: Msg, tz: TimeZone) -> Thread {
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

    pub(super) fn carry_over(&mut self, other: &Thread) {
        self.unfetchable.extend(other.unfetchable.iter().cloned());
        self.parent.clone_from(&other.parent);
        self.head.clone_from(&other.head);
    }

    pub(super) fn is_replies(&self) -> bool {
        !self.parent.is_empty()
    }

    pub(super) fn held(&self, id: &str) -> Option<&Msg> {
        let head = self.head.as_ref().filter(|h| text(&h.msg, "id") == id);
        self.bubbles.get(id).or(head).map(|b| &b.msg)
    }

    pub(super) fn set_head(&mut self, m: Msg) {
        let shown = self.shown_fields(&m);
        self.head = Some(Bubble {
            msg: m,
            shown,
            run: false,
            album_head: None,
            album_members: None,
            made: 0,
            shown_first_as: None,
            own_files: Msg::new(),
        });
    }

    fn heads_taken(&mut self, rows: Vec<Msg>) -> Vec<Msg> {
        let (heads, replies): (Vec<Msg>, Vec<Msg>) =
            rows.into_iter().partition(|m| text(m, "id") == self.parent);
        for head in heads {
            self.set_head(head);
        }
        replies
    }

    fn unread_from_head(&mut self) {
        if !self.is_replies() {
            return;
        }
        let unread = self
            .head
            .as_ref()
            .map_or(0, |h| int(h.msg.get("unread_replies")));
        self.chat.insert("unread".into(), unread.into());
    }

    fn replies_count(&self) -> i64 {
        let held = i64::try_from(self.bubbles.len()).unwrap_or(i64::MAX);
        self.head
            .as_ref()
            .map(|h| int(h.msg.get("replies")))
            .filter(|&count| count > 0)
            .unwrap_or(held)
    }

    fn head_rows(&self, maps: &Maps) -> Vec<Value> {
        let mut out = Vec::new();
        if let Some(head) = &self.head {
            let mut row = self.shown_message(&self.parent, head, maps);
            row.insert("type".into(), "msg".into());
            row.insert("run".into(), false.into());
            row.insert("head".into(), true.into());
            if let Some(summary) = replies_rows::summary(&head.msg) {
                row.insert("replies".into(), summary);
            }
            out.push(Value::Object(row));
        }
        let count = self.replies_count();
        if count > 0 {
            out.push(
                json!({"id": "#count", "type": "count", "text": replies_rows::count_line(count)}),
            );
        }
        out
    }

    fn chat_name(&self) -> String {
        let name = text(&self.chat, "name");
        if look::is_channel(&self.chat) {
            format!("#{name}")
        } else {
            name.to_string()
        }
    }

    pub(super) fn replies_state(&self) -> Value {
        let following = self
            .head
            .as_ref()
            .is_some_and(|h| py::truthy_opt(h.msg.get("following")));
        json!({"loading": self.loading, "more": self.more, "following": following,
               "count": self.replies_count(), "chat_name": self.chat_name(),
               "typing": self.about.typing()})
    }

    fn id(&self) -> &str {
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

    pub(super) fn open(&mut self) {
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

    pub(super) fn page(&mut self, serial: u64, rows: Vec<Msg>, kind: PageKind) {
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

    pub(super) fn older(&mut self) -> bool {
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

    pub(super) fn read(&mut self) {
        if self.viewer.attended && self.viewer.at_bottom && py::truthy_opt(self.chat.get("unread"))
        {
            self.chat.insert("unread".into(), 0.into());
            self.calls.push(Call::MarkRead);
        }
    }

    fn day_start(&self, t: i64) -> i64 {
        look::day_start(t, &self.tz)
    }

    fn at(&self, id: &str) -> Option<usize> {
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

    fn place(&mut self, m: Msg, previous: Option<&Msg>, before: Option<&Item>) {
        let placing = self.placing(&m, previous);
        self.put_bubble(m, placing, before);
    }

    fn placing(&self, m: &Msg, previous: Option<&Msg>) -> Placing {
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

    fn put_bubble(&mut self, m: Msg, placing: Placing, before: Option<&Item>) {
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

    fn album_head(&self, previous: Option<&Msg>, m: &Msg) -> Option<String> {
        let album = text(m, "album");
        let p = previous?;
        if album.is_empty() || text(p, "album") != album {
            return None;
        }
        let before = self.bubbles.get(text(p, "id"))?;
        if !groups(&before.msg) {
            return None;
        }
        Some(
            before
                .album_head
                .clone()
                .unwrap_or_else(|| text(p, "id").to_string()),
        )
    }

    fn join(&mut self, head: &str, member: &str) {
        let h = self
            .bubbles
            .get_mut(head)
            .expect("an album's head is a bubble");
        h.album_members
            .get_or_insert_with(|| vec![head.to_string()])
            .push(member.to_string());
        self.bubbles
            .get_mut(member)
            .expect("an album's member is a bubble")
            .album_head = Some(head.to_string());
    }

    fn dissolve(&mut self, id: &str) -> Vec<String> {
        let b = &self.bubbles[id];
        let head = match (&b.album_head, &b.album_members) {
            (Some(h), _) => h.clone(),
            (None, Some(_)) => id.to_string(),
            _ => return Vec::new(),
        };
        let members = self
            .bubbles
            .get_mut(&head)
            .and_then(|h| h.album_members.take())
            .unwrap_or_default();
        let rest: Vec<String> = members.into_iter().skip(1).collect();
        let mut after = self.at(&head);
        for m in &rest {
            if let Some(b) = self.bubbles.get_mut(m) {
                b.album_head = None;
            }
            if let Some(a) = after {
                self.items.insert(a + 1, Item::Msg(m.clone()));
                after = Some(a + 1);
            }
        }
        let mut out = vec![head];
        out.extend(rest);
        out
    }

    fn regroup(&mut self, ids: &[String]) {
        let mut head: Option<String> = None;
        for id in ids {
            let Some(b) = self.bubbles.get(id) else {
                continue;
            };
            if !groups(&b.msg) {
                head = None;
            } else if let Some(h) = &head {
                if let Some(i) = self.at(id) {
                    self.items.remove(i);
                }
                self.join(h, id);
            } else {
                head = Some(id.clone());
            }
        }
    }

    fn want(&mut self, id: &str) {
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

    pub(super) fn fetched(&mut self, serial: u64, id: &str, made: u64, path: Option<String>) {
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

    fn add(&mut self, m: Msg) {
        let id = text(&m, "id").to_string();
        if self.bubbles.contains_key(&id) {
            self.redo(&id, m);
            return;
        }
        let last = self.last.take();
        self.place(m.clone(), last.as_ref(), None);
        if self.first.is_none() {
            self.first = Some(m.clone());
        }
        self.last = Some(m);
    }

    fn known_update(&mut self, m: &Msg) {
        let id = text(m, "id");
        for known in [&mut self.first, &mut self.last].into_iter().flatten() {
            if text(known, "id") == id {
                for (k, v) in m {
                    known.insert(k.clone(), v.clone());
                }
            }
        }
    }

    fn redo(&mut self, id: &str, mut m: Msg) {
        let b = self.bubbles.get_mut(id).expect("redone bubbles exist");
        if kind(&b.msg) == kind(&m) {
            m.extend(b.own_files.clone());
        } else {
            b.own_files.clear();
        }
        let old = &self.bubbles[id];
        if old.msg == m {
            return;
        }
        let poll_counts_changed = kind(&old.msg) == "poll"
            && py::truthy_opt(old.msg.get("options"))
            && m.get("options") == old.msg.get("options")
            && same_but_poll_counts(&m, &old.msg);
        self.known_update(&m);
        let shown = self.shown_fields(&m);
        if poll_counts_changed {
            let b = self.bubbles.get_mut(id).expect("redone bubbles exist");
            b.msg = m;
            b.shown = shown;
            return;
        }
        let album = self.dissolve(id);
        self.mades += 1;
        let b = self.bubbles.get_mut(id).expect("redone bubbles exist");
        b.msg = m;
        b.shown = shown;
        b.made = self.mades;
        if !album.is_empty() {
            self.regroup(&album);
        }
        self.want(id);
    }

    pub(super) fn message(&mut self, m: Msg, now: Instant) {
        if self.is_replies() && text(&m, "id") == self.parent {
            return self.set_head(m);
        }
        let new = !self.bubbles.contains_key(text(&m, "id"));
        if let Some(mine) = self.sent_copy(&m).filter(|_| new) {
            return self.came(&mine, m);
        }
        let theirs = !py::truthy_opt(m.get("me"));
        let name = text(&m, "name").to_string();
        self.add(m);
        if new && theirs {
            let n = int(self.chat.get("unread")) + 1;
            self.chat.insert("unread".into(), n.into());
            self.about.said(&name, now);
        }
        if self.viewer.at_bottom {
            self.read();
        }
    }

    pub(super) fn deleted(&mut self, id: &str) {
        if self.is_replies() && id == self.parent {
            self.head = None;
            return;
        }
        if !self.bubbles.contains_key(id) {
            return;
        }
        let album = self.dissolve(id);
        self.bubbles.remove(id);
        if let Some(i) = self.at(id) {
            self.items.remove(i);
        }
        if !album.is_empty() {
            let rest: Vec<String> = album.into_iter().filter(|x| x != id).collect();
            self.regroup(&rest);
        }
    }

    pub(super) fn status(&mut self, id: &str, status: i64) {
        if let Some(b) = self.bubbles.get_mut(id) {
            b.msg.insert("status".into(), status.into());
            b.shown = shown_of(&self.chat, &self.account, &b.msg, &self.tz);
        }
    }

    pub(super) fn message_kind(&self, id: &str) -> Option<&str> {
        self.bubbles.get(id).map(|b| kind(&b.msg))
    }

    fn shown_fields(&self, m: &Msg) -> Msg {
        shown_of(&self.chat, &self.account, m, &self.tz)
    }

    pub(super) fn history(&mut self, chat: &str) -> bool {
        if self.is_replies() || (!chat.is_empty() && chat != self.id()) {
            return false;
        }
        self.more = true;
        self.asked_phone = false;
        if self.bubbles.is_empty() {
            self.calls.push(Call::Viewing(false));
            self.open();
        }
        true
    }

    pub(super) fn expect(
        &mut self,
        words: &Words,
        reply: &str,
        outgoing: &Outgoing,
        now: i64,
    ) -> Option<String> {
        if self.loading && self.bubbles.is_empty() {
            return None;
        }
        self.sent_count += 1;
        let id = format!("sending-{}", self.sent_count);
        let (quoted, quoted_id) = self
            .bubbles
            .get(reply)
            .map_or(("", ""), |b| (text(&b.msg, "text"), reply));
        let mut mine: Msg = [
            ("id", Value::from(id.as_str())),
            ("sender", "".into()),
            ("name", "".into()),
            ("me", true.into()),
            ("ts", now.into()),
            ("kind", "text".into()),
            ("text", words.shown.as_str().into()),
            ("mentions", json!(words.mentions)),
            ("status", SENDING.into()),
            ("quoted", quoted.into()),
            ("quoted_id", quoted_id.into()),
            ("as_sent", words.as_sent.as_str().into()),
            ("reply", reply.into()),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect();
        match outgoing {
            Outgoing::Mail { everyone, files } => {
                mine.insert("kind".into(), MAIL.into());
                mine.insert("everyone".into(), (*everyone).into());
                mine.insert("files".into(), json!(files));
            }
            Outgoing::Reply { in_chat } => {
                mine.insert("parent".into(), self.parent.as_str().into());
                mine.insert("in_chat".into(), (*in_chat).into());
            }
            Outgoing::File { path } => expecting_file(&mut mine, path),
            Outgoing::ReplyFile { path, in_chat } => {
                expecting_file(&mut mine, path);
                mine.insert("parent".into(), self.parent.as_str().into());
                mine.insert("in_chat".into(), (*in_chat).into());
            }
            Outgoing::Text { .. } => {}
        }
        let own_files: Msg = mine
            .get("media")
            .map(|path| ("media".to_string(), path.clone()))
            .into_iter()
            .collect();
        self.add(mine);
        if let Some(b) = self.bubbles.get_mut(&id) {
            b.own_files = own_files;
        }
        self.expected.push(Expected {
            id: id.clone(),
            sent_id: None,
        });
        Some(id)
    }

    fn sent_copy(&self, m: &Msg) -> Option<String> {
        if !py::truthy_opt(m.get("me")) {
            return None;
        }
        let id = text(m, "id");
        if let Some(named) = self
            .expected
            .iter()
            .find(|e| e.sent_id.as_deref() == Some(id))
        {
            return Some(named.id.clone());
        }
        let words = text(m, "text").replace("@~ ", "@");
        let same_words = |e: &&Expected| {
            self.bubbles
                .get(&e.id)
                .is_some_and(|b| text(&b.msg, "text") == words || text(&b.msg, "as_sent") == words)
        };
        self.expected.iter().find(same_words).map(|e| e.id.clone())
    }

    fn came(&mut self, mine: &str, m: Msg) {
        self.expected.retain(|e| e.id != mine);
        let Some(mut bubble) = self.bubbles.remove(mine) else {
            return;
        };
        bubble.shown_first_as = Some(mine.to_string());
        let id = text(&m, "id").to_string();
        self.bubbles.insert(id.clone(), bubble);
        for item in &mut self.items {
            if matches!(item, Item::Msg(shown) if shown == mine) {
                *item = Item::Msg(id.clone());
            }
        }
        for known in [&mut self.first, &mut self.last].into_iter().flatten() {
            if text(known, "id") == mine {
                known.insert("id".into(), id.clone().into());
            }
        }
        self.redo(&id, m);
    }

    pub(super) fn first_frame_made(&mut self, sending: &str, still: &str) -> bool {
        let Some(id) = self
            .bubbles
            .iter()
            .find(|(id, b)| *id == sending || b.shown_first_as.as_deref() == Some(sending))
            .map(|(id, _)| id.clone())
        else {
            return false;
        };
        let b = self.bubbles.get_mut(&id).expect("found above");
        b.own_files.insert("poster".into(), still.into());
        let m = b.msg.clone();
        self.redo(&id, m);
        true
    }

    pub(super) fn sent_as(&mut self, mine: &str, message_id: &str) {
        let Some(at) = self.expected.iter().position(|e| e.id == mine) else {
            return;
        };
        if self.bubbles.contains_key(message_id) {
            self.unexpect(mine);
        } else {
            self.expected[at].sent_id = Some(message_id.to_string());
        }
    }

    pub(super) fn unexpect(&mut self, mine: &str) {
        if !self.expected.iter().any(|e| e.id == mine) {
            return;
        }
        self.expected.retain(|e| e.id != mine);
        self.take_out(mine);
    }

    pub(super) fn not_sent(&mut self, mine: &str) {
        if !self.expected.iter().any(|e| e.id == mine) {
            return;
        }
        self.expected.retain(|e| e.id != mine);
        self.status(mine, FAILED);
    }

    pub(super) fn unsent(&self, id: &str) -> Option<Unsent> {
        let b = self
            .bubbles
            .get(id)
            .filter(|b| id.starts_with("sending-") && int(b.msg.get("status")) == FAILED)?;
        let path = text(&b.msg, "media");
        let outgoing = if kind(&b.msg) == MAIL {
            Outgoing::Mail {
                everyone: py::truthy_opt(b.msg.get("everyone")),
                files: strings(&b.msg, "files"),
            }
        } else if !path.is_empty() && self.is_replies() {
            Outgoing::ReplyFile {
                path: path.to_string(),
                in_chat: py::truthy_opt(b.msg.get("in_chat")),
            }
        } else if !path.is_empty() {
            Outgoing::File {
                path: path.to_string(),
            }
        } else if self.is_replies() {
            Outgoing::Reply {
                in_chat: py::truthy_opt(b.msg.get("in_chat")),
            }
        } else {
            Outgoing::Text { preview: true }
        };
        let typed = text(&b.msg, "text");
        let typed = if path.is_empty() {
            typed
        } else {
            bubble::after_label(typed)
        };
        Some(Unsent {
            words: Words {
                shown: typed.to_string(),
                as_sent: text(&b.msg, "as_sent").to_string(),
                mentions: strings(&b.msg, "mentions"),
            },
            reply: text(&b.msg, "reply").to_string(),
            outgoing,
        })
    }

    pub(super) fn drop_unsent(&mut self, id: &str) -> bool {
        if self.unsent(id).is_none() {
            return false;
        }
        self.take_out(id);
        true
    }

    pub(super) fn fetch_asked(&mut self, id: &str) -> Option<u64> {
        let b = self.bubbles.get(id)?;
        let progress = PICTURES
            .contains(&kind(&b.msg))
            .then(|| NOTHING_YET.to_string());
        let made = b.made;
        self.asked_fetches
            .insert(id.to_string(), AskedFetch { progress });
        Some(made)
    }

    pub(super) fn progress(&mut self, id: &str, done: i64, total: i64) -> bool {
        let Some(progress) = self
            .asked_fetches
            .get_mut(id)
            .and_then(|asked| asked.progress.as_mut())
        else {
            return false;
        };
        if total <= 0 {
            return false;
        }
        let share = (done as f64 / total as f64).min(1.0);
        *progress = format!("{}%", py::round(share * 100.0));
        true
    }

    pub(super) fn fetch_answered(&mut self, id: &str, made: u64, path: &str) -> Fetched {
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

    fn take_out(&mut self, mine: &str) {
        self.bubbles.remove(mine);
        if let Some(at) = self.at(mine) {
            self.items.remove(at);
            let day_left_empty =
                at == self.items.len() && at > 0 && matches!(self.items[at - 1], Item::Day { .. });
            if day_left_empty {
                self.items.remove(at - 1);
            }
        }
        if self.last.as_ref().is_some_and(|m| text(m, "id") == mine) {
            self.last = self.last_shown();
        }
        if self.first.as_ref().is_some_and(|m| text(m, "id") == mine) {
            self.first = None;
        }
    }

    fn last_shown(&self) -> Option<Msg> {
        let id = self.items.iter().rev().find_map(|item| match item {
            Item::Msg(id) => Some(id),
            Item::Day { .. } | Item::Unread { .. } => None,
        })?;
        let b = self.bubbles.get(id)?;
        let last_member = b
            .album_members
            .as_ref()
            .and_then(|members| members.last())
            .and_then(|member| self.bubbles.get(member));
        Some(last_member.unwrap_or(b).msg.clone())
    }

    #[cfg(test)]
    fn has_messages(&self) -> bool {
        !self.bubbles.is_empty()
    }

    fn shown_message(&self, id: &str, b: &Bubble, maps: &Maps) -> Msg {
        let mut row = b.msg.clone();
        row.extend(b.shown.clone());
        if let Some((latitude, longitude)) = drawn_map(&b.msg) {
            row.insert("map_tiles".into(), maps.shown(latitude, longitude).into());
        }
        if let Some(asked) = self.asked_fetches.get(id) {
            row.insert("stamp".into(), FETCHING.into());
            row.remove("ticks");
            if let Some(progress) = &asked.progress {
                row.insert("progress".into(), progress.clone().into());
            }
        }
        row
    }

    fn row_of(&self, id: &str, maps: &Maps, now: i64) -> Value {
        let b = &self.bubbles[id];
        let mut row = self.shown_message(id, b, maps);
        row.insert("type".into(), "msg".into());
        row.insert("run".into(), b.run.into());
        if let Some(first) = &b.shown_first_as {
            row.insert("list_id".into(), first.as_str().into());
        }
        if let Some(summary) = replies_rows::summary(&b.msg) {
            row.insert("replies".into(), summary);
        }
        if !self.is_replies() && py::truthy_opt(b.msg.get("in_chat")) {
            let parent = self.bubbles.get(text(&b.msg, "parent")).map(|p| &p.msg);
            row.insert(
                "in_chat_line".into(),
                replies_rows::in_chat_line(parent).into(),
            );
            row.insert(
                "in_chat_rich".into(),
                replies_rows::in_chat_rich(parent).into(),
            );
        }
        elsewhere::dress(&mut row, &b.msg, now, &self.tz);
        availability::dress_sender(&mut row, &b.msg);
        if let Some(members) = &b.album_members {
            let grid: Vec<Value> = members
                .iter()
                .skip(1)
                .filter_map(|m| Some((m, self.bubbles.get(m)?)))
                .map(|(m, member)| Value::Object(self.shown_message(m, member, maps)))
                .collect();
            row.insert("grid".into(), grid.into());
        }
        Value::Object(row)
    }

    fn in_topic(&self, id: &str, topic: Option<i64>) -> bool {
        topic.is_none_or(|topic| {
            self.bubbles
                .get(id)
                .is_some_and(|b| int(b.msg.get("topic")) == topic)
        })
    }

    pub(super) fn rows(&self, now: i64, maps: &Maps, topic: Option<i64>) -> Vec<Value> {
        let mut out: Vec<Value> = Vec::with_capacity(self.items.len() + 3);
        if self.is_replies() {
            out.extend(self.head_rows(maps));
        }
        let mut day: Option<Value> = None;
        for item in &self.items {
            match item {
                Item::Day { n, ts } => {
                    let line = json!({"id": format!("#day/{n}"), "type": "day", "text": look::day_name(*ts, now, &self.tz)});
                    if topic.is_some() {
                        day = Some(line);
                    } else {
                        out.push(line);
                    }
                }
                Item::Unread { count } => {
                    out.extend(day.take());
                    out.push(
                        json!({"id": "#unread", "type": "unread", "text": self.unread_line(*count)}),
                    );
                }
                Item::Msg(id) if self.in_topic(id, topic) => {
                    out.extend(day.take());
                    out.push(self.row_of(id, maps, now));
                }
                Item::Msg(_) => {}
            }
        }

        if self.about.typing() {
            out.push(json!({"id": "#typing", "type": "typing"}));
        }
        out
    }

    pub(super) fn state(&self) -> Value {
        let pins: Vec<Value> = self.pins.iter().map(|pin| json!({"id": pin.id, "line": if pin.line.is_empty() { "A message" } else { &pin.line }})).collect();
        let labels = self
            .chat
            .get("labels")
            .cloned()
            .unwrap_or_else(|| json!([]));
        json!({"loading": self.loading, "more": self.more, "about": self.about.text(), "typing": self.about.typing(),
               "chat": Value::Object(self.chat.clone()), "pins": pins, "labels": labels})
    }

    pub(super) fn chat_changed(&mut self, chat: &Msg) -> bool {
        let mut changed = false;
        for field in FIELDS_FOLLOWING_THE_CHAT {
            let Some(now) = chat.get(field) else {
                continue;
            };
            if self.chat.get(field) != Some(now) {
                self.chat.insert(field.into(), now.clone());
                changed = true;
            }
        }
        changed
    }

    #[cfg(test)]
    fn snapshot(&self, now: i64) -> Value {
        let mut out = Vec::new();
        for item in &self.items {
            out.push(match item {
                Item::Day { ts, .. } => json!(["day", look::day_name(*ts, now, &self.tz)]),
                Item::Unread { count } => json!(["unread", self.unread_line(*count)]),
                Item::Msg(id) => {
                    let b = &self.bubbles[id];
                    json!([
                        "msg",
                        id,
                        b.run,
                        b.album_members.as_ref().map(|m| m[1..].to_vec())
                    ])
                }
            });
        }
        if self.about.typing() {
            out.push(json!(["typing"]));
        }
        Value::Array(out)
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

impl Thread {
    fn unread_line(&self, count: usize) -> String {
        let (one, many) = if self.is_replies() {
            ("reply", "replies")
        } else {
            ("message", "messages")
        };
        let noun = if count == 1 { one } else { many };
        format!("{count} unread {noun}")
    }
}

#[cfg(test)]
mod goldens {
    use super::*;

    const GOLDENS: &str = include_str!("../../../../goldens/inbox_thread.jsonl");
    const NOW: i64 = 1_794_729_600;
    const CHAT: &str = "chat@demo";

    struct Daemon {
        history: Vec<Msg>,
        media: HashMap<String, (u64, u64)>,
    }

    impl Daemon {
        fn messages(&self, before: i64) -> Vec<Msg> {
            let top = if before > 0 { before } else { i64::MAX };
            let mut h: Vec<&Msg> = self
                .history
                .iter()
                .filter(|m| int(m.get("ts")) <= top)
                .collect();
            h.sort_by(|a, b| {
                (int(a.get("ts")), text(a, "id")).cmp(&(int(b.get("ts")), text(b, "id")))
            });
            let from = h.len().saturating_sub(PAGE as usize);
            h[from..].iter().map(|m| (*m).clone()).collect()
        }
    }

    fn run(t: &mut Thread, d: &mut Daemon) -> Vec<Value> {
        let mut said = Vec::new();
        while !t.calls.is_empty() {
            let calls: Vec<Call> = t.calls.drain(..).collect();
            let mut after = Vec::new();
            for c in calls {
                match c {
                    Call::Messages {
                        serial,
                        before,
                        kind,
                    } => {
                        said.push(json!(["ListMessages", CHAT, before, PAGE]));
                        let rows = d.messages(before);
                        t.page(serial, rows, kind);
                        said.extend(run(t, d));
                    }
                    Call::Pins { .. } => after.push(json!(["Pins", CHAT])),
                    Call::Viewing(true) => after.push(json!(["Viewing", CHAT])),
                    Call::Viewing(false) => said.push(json!(["Viewing", ""])),
                    Call::MoreHistory => said.push(json!(["MoreHistory", CHAT])),
                    Call::MarkRead => said.push(json!(["MarkRead", CHAT])),
                    Call::MapTiles { .. } => {}
                    Call::Media { id, made, serial } => {
                        said.push(json!(["Media", CHAT, id]));
                        d.media.insert(id, (made, serial));
                    }
                }
            }
            said.extend(after);
        }
        said
    }

    fn msg(v: &Value) -> Msg {
        v.as_object().unwrap().clone()
    }

    struct Scenario {
        thread: Option<Thread>,
        daemon: Daemon,
        held: Vec<Msg>,
        clock: Instant,
        tz: TimeZone,
    }

    impl Scenario {
        fn opened(&mut self, op: &[Value]) -> Vec<Value> {
            self.daemon.history = op[2].as_array().unwrap().iter().map(msg).collect();
            self.held = op[3].as_array().unwrap().iter().map(msg).collect();
            let mut thread = Thread::new(msg(&op[1]), self.tz.clone());
            thread.open();
            let said = run(&mut thread, &mut self.daemon);
            self.thread = Some(thread);
            said
        }

        fn history_came(&mut self, chat: &str) {
            if !self.held.is_empty() {
                let mut history = std::mem::take(&mut self.held);
                history.append(&mut self.daemon.history);
                self.daemon.history = history;
            }
            let t = self.thread.as_mut().unwrap();
            let had = t.has_messages();
            if t.history(chat) && had {
                t.older();
            }
        }

        fn signal(&mut self, what: &str, op: &[Value]) -> Vec<Value> {
            if what == "history" {
                self.history_came(op[1].as_str().unwrap());
            }
            let t = self.thread.as_mut().unwrap();
            let arg = |i: usize| op[i].as_str().unwrap();
            match what {
                "message" => {
                    let m = msg(&op[1]);
                    if !self.daemon.history.iter().any(|h| h["id"] == m["id"]) {
                        self.daemon.history.push(m.clone());
                    }
                    t.message(m, self.clock);
                }
                "deleted" => t.deleted(arg(1)),
                "status" => t.status(arg(1), op[2].as_i64().unwrap()),
                "history" => {}
                "older" => {
                    t.older();
                }
                "activity" => t.about.activity(arg(1), arg(2), self.clock),
                "presence" => t.about.seen(
                    op[1].as_bool().unwrap(),
                    op[2].as_i64().unwrap(),
                    NOW,
                    &self.tz,
                ),
                "fetched" => {
                    let (made, serial) = self.daemon.media.remove(arg(1)).unwrap();
                    t.fetched(serial, arg(1), made, op[2].as_str().map(String::from));
                }
                other => panic!("{other}"),
            }
            run(t, &mut self.daemon)
        }
    }

    fn check_step(t: &Thread, step: &Value, items: &Value, said: Vec<Value>, ctx: &str) {
        assert_eq!(t.snapshot(NOW), *items, "{ctx}");
        assert_eq!(Value::Array(said), step["calls"], "{ctx}");
        assert_eq!(json!(t.more), step["more"], "{ctx}");
        assert_eq!(json!(t.loading), step["loading"], "{ctx}");
        assert_eq!(json!(t.asked_phone), step["asked_phone"], "{ctx}");
        assert_eq!(json!(t.about.text()), step["about"], "{ctx}");
        assert_eq!(json!(t.fetching), step["fetching"], "{ctx}");
        assert_eq!(json!(t.to_fetch), step["to_fetch"], "{ctx}");
        assert_eq!(json!(int(t.chat.get("unread"))), step["unread"], "{ctx}");
    }

    fn check_end(t: &Thread, c: &Value, n: usize) {
        let fin = c["final"].as_object().unwrap();
        assert_eq!(fin.len(), t.bubbles.len(), "scenario {n}");
        for (id, m) in fin {
            assert_eq!(
                Value::Object(t.bubbles[id].msg.clone()),
                *m,
                "scenario {n}: {id}"
            );
        }
        assert_eq!(
            json!(t.first.as_ref().map(|m| text(m, "id"))),
            c["first"],
            "scenario {n}"
        );
        assert_eq!(
            json!(t.last.as_ref().map(|m| text(m, "id"))),
            c["last"],
            "scenario {n}"
        );
    }

    #[test]
    fn threads_against_their_python() {
        let tz = TimeZone::get("Europe/Berlin").unwrap();
        let (mut scenarios, mut steps) = (0, 0);
        for (n, line) in GOLDENS.lines().enumerate() {
            let c: Value = serde_json::from_str(line).unwrap();
            if c.get("bubble").is_some() {
                continue;
            }
            let mut scenario = Scenario {
                thread: None,
                daemon: Daemon {
                    history: Vec::new(),
                    media: HashMap::new(),
                },
                held: Vec::new(),
                clock: Instant::now(),
                tz: tz.clone(),
            };
            let mut items = Value::Null;
            for step in c["steps"].as_array().unwrap() {
                let op = step["op"].as_array().unwrap();
                let what = op[0].as_str().unwrap();
                let said = if what == "open" {
                    scenario.opened(op)
                } else {
                    scenario.signal(what, op)
                };
                if !step["items"].is_null() {
                    items = step["items"].clone();
                }
                let ctx = format!("scenario {n}, step {steps}: {}", step["op"]);
                check_step(scenario.thread.as_ref().unwrap(), step, &items, said, &ctx);
                steps += 1;
            }
            check_end(scenario.thread.as_ref().unwrap(), &c, n);
            scenarios += 1;
        }
        assert_eq!(scenarios, 63);
        assert!(steps > 800, "{steps}");
    }
}

#[cfg(test)]
mod replies {
    use super::*;

    fn message(id: &str, ts: i64) -> Msg {
        json!({"id": id, "sender": "a", "name": "A", "me": false, "ts": ts, "kind": "text", "text": id})
            .as_object()
            .unwrap()
            .clone()
    }

    #[test]
    fn a_full_page_holding_the_parent_still_offers_older_replies() {
        let mut t = Thread::new(
            json!({"id": "C1"}).as_object().unwrap().clone(),
            TimeZone::UTC,
        );
        t.parent = "p".into();
        t.open();
        let mut page = vec![message("p", 1000)];
        page.extend((1..PAGE).map(|n| message(&format!("r{n}"), 1000 + i64::from(n))));
        t.page(t.serial, page, PageKind::Opening);
        assert!(t.more);
        assert_eq!(t.replies_state()["count"], i64::from(PAGE) - 1);
        assert!(
            !t.calls
                .iter()
                .any(|c| matches!(c, Call::Pins { .. } | Call::MoreHistory))
        );
    }
}

#[cfg(test)]
mod fetching {
    use super::*;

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
        let made = t.fetch_asked("p1").unwrap();
        assert_eq!(
            (row(&t)["stamp"].clone(), row(&t)["progress"].clone()),
            (json!("Fetching…"), json!("0%"))
        );
        assert!(!t.progress("p1", 1, 0));
        assert!(t.progress("p1", 125, 1000));
        assert_eq!(row(&t)["progress"], "12%");
        assert_eq!(
            t.fetch_answered("p1", made, "/tmp/view.jpg"),
            Fetched::Shown
        );
        let shown = row(&t);
        assert_eq!(
            (shown["stamp"].clone(), shown["media"].clone()),
            (json!("07:50"), json!("/tmp/view.jpg"))
        );
        assert_eq!(shown.get("progress"), None);
        assert_eq!(shown["caption"], "the view");
        assert!(!t.progress("p1", 5, 10));
    }
}

#[cfg(test)]
mod expecting_a_file {
    use super::*;

    fn opened() -> Thread {
        let mut t = Thread::new(
            json!({"id": "a@x"}).as_object().unwrap().clone(),
            TimeZone::UTC,
        );
        t.open();
        let seed = json!({"id": "s1", "sender": "b@x", "name": "B", "me": false,
                          "ts": 1_794_728_000, "kind": "text", "text": "hi"})
        .as_object()
        .unwrap()
        .clone();
        t.page(t.serial, vec![seed], PageKind::Opening);
        t
    }

    fn words(shown: &str) -> Words {
        Words {
            shown: shown.to_string(),
            as_sent: shown.to_string(),
            mentions: Vec::new(),
        }
    }

    fn row(t: &Thread, id: &str) -> Value {
        let maps = Maps::new();
        t.rows(1_794_729_600, &maps, None)
            .into_iter()
            .find(|r| r["id"] == id)
            .unwrap()
    }

    #[test]
    fn an_image_send_shows_at_once_with_a_sending_clock() {
        let mut t = opened();
        let id = t
            .expect(
                &words("the view"),
                "",
                &Outgoing::File {
                    path: "/tmp/pic.jpg".into(),
                },
                1_794_729_000,
            )
            .expect("an open thread expects the send");
        let shown = row(&t, &id);
        assert_eq!(shown["kind"], "image");
        assert_eq!(shown["media"], "/tmp/pic.jpg");
        assert_eq!(shown["me"], true);
        assert_eq!(shown["ticks"], "sending");
    }

    #[test]
    fn a_failed_image_keeps_its_path_to_send_again() {
        let mut t = opened();
        let id = t
            .expect(
                &words(""),
                "",
                &Outgoing::File {
                    path: "/tmp/clip.mp4".into(),
                },
                1_794_729_000,
            )
            .expect("an open thread expects the send");
        assert_eq!(row(&t, &id)["kind"], "video");
        t.not_sent(&id);
        assert_eq!(row(&t, &id)["ticks"], "failed");
        let unsent = t.unsent(&id).expect("a failed file is unsent");
        assert_eq!(
            unsent.outgoing,
            Outgoing::File {
                path: "/tmp/clip.mp4".into()
            }
        );
        assert!(t.drop_unsent(&id));
    }

    #[test]
    fn a_sending_photo_shows_its_caption_and_sends_it_again_as_typed() {
        let mut t = opened();
        let id = t
            .expect(
                &words("the hills"),
                "",
                &Outgoing::File {
                    path: "/tmp/pic.jpg".into(),
                },
                1_794_729_000,
            )
            .expect("an open thread expects the send");
        assert_eq!(row(&t, &id)["caption"], "the hills");
        t.not_sent(&id);
        let unsent = t.unsent(&id).expect("a failed file is unsent");
        assert_eq!(unsent.words.shown, "the hills");
    }

    fn sent_picture(t: &mut Thread, path: &str) -> String {
        t.expect(
            &words(""),
            "",
            &Outgoing::File { path: path.into() },
            1_794_729_000,
        )
        .expect("an open thread expects the send")
    }

    #[test]
    fn the_sent_copy_keeps_the_row_and_the_local_picture() {
        let mut t = opened();
        let sending = sent_picture(&mut t, "/tmp/pic.jpg");
        t.sent_as(&sending, "m9");
        let copy = json!({"id": "m9", "sender": "a@x", "name": "A", "me": true,
                          "ts": 1_794_729_001, "kind": "image", "text": "", "media": ""})
        .as_object()
        .unwrap()
        .clone();
        t.message(copy, Instant::now());
        let shown = row(&t, "m9");
        assert_eq!(shown["list_id"], sending.as_str());
        assert_eq!(shown["media"], "/tmp/pic.jpg");
    }

    #[test]
    fn a_video_being_sent_shows_its_first_frame() {
        let mut t = opened();
        let sending = sent_picture(&mut t, "/tmp/clip.mp4");
        assert!(t.first_frame_made(&sending, "/cache/still.jpg"));
        assert_eq!(row(&t, &sending)["poster"], "/cache/still.jpg");
        t.sent_as(&sending, "m9");
        let copy = json!({"id": "m9", "sender": "a@x", "name": "A", "me": true,
                          "ts": 1_794_729_001, "kind": "video", "text": "",
                          "media": "/tmp/clip.mp4", "poster": "/wa/m9.poster.jpg"})
        .as_object()
        .unwrap()
        .clone();
        t.message(copy, Instant::now());
        assert_eq!(row(&t, "m9")["poster"], "/cache/still.jpg");
    }

    #[test]
    fn a_replaced_picture_is_fetched_again() {
        let mut t = opened();
        let picture = |media: &str| {
            json!({"id": "p1", "sender": "b@x", "name": "B", "me": false,
                   "ts": 1_794_729_001, "kind": "image", "text": "", "media": media})
            .as_object()
            .unwrap()
            .clone()
        };
        t.message(picture("/media/old.jpg"), Instant::now());
        t.message(picture(""), Instant::now());
        assert_eq!(row(&t, "p1")["media"], "");
    }
}
