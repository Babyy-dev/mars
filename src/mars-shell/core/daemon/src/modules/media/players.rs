use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::mem;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
#[cfg(test)]
use serde_json::json;
use serde_json::{Map, Value};

use super::text;
use crate::util::py;

const FROZEN_AFTER_SECS: f64 = 1.5;
const SAMPLE_EVERY_SECS: f64 = 2.0;
const RECHECK_LOST_SECS: f64 = 0.5;
const REPORT_MOVED_SECS: f64 = 0.05;
const REPLAY_NEAR_END_SECS: f64 = 2.0;
const DROPPED_TO_SECS: f64 = 0.5;
const DROPPED_FROM_SECS: f64 = 2.0;
const MICROS_PER_SECOND: f64 = 1e6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Status {
    Playing,
    Paused,
    Stopped,
}

impl From<&str> for Status {
    fn from(name: &str) -> Status {
        match name {
            "Playing" => Status::Playing,
            "Paused" => Status::Paused,
            _ => Status::Stopped,
        }
    }
}

impl Status {
    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Status::Playing => "Playing",
            Status::Paused => "Paused",
            Status::Stopped => "Stopped",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Arrival {
    AtStart,
    WhileRunning,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Reading {
    Estimate,
    Asked(Option<f64>),
    Seeked(f64),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "MPRIS's five independent Can* properties"
)]
pub(super) struct Can {
    pub play: bool,
    pub pause: bool,
    pub next: bool,
    pub previous: bool,
    pub seek: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Player {
    pub instance: String,
    pub status: Status,
    pub meta: Map<String, Value>,
    pub can: Can,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Track {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub length: f64,
    pub art: String,
    pub url: String,
}

impl Track {
    #[must_use]
    pub(super) fn key(&self) -> String {
        format!("{}\n{}", self.title, self.url)
    }

    #[must_use]
    pub(super) fn names(&self) -> text::Names<'_> {
        text::Names {
            title: &self.title,
            artist: &self.artist,
            album: &self.album,
            url: &self.url,
        }
    }

    #[cfg(test)]
    pub(super) fn json(&self) -> Value {
        json!({"title": self.title, "artist": self.artist, "album": self.album, "length": self.length, "art": self.art, "url": self.url})
    }
}

fn str_of(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => py::stringify(other),
    }
}

fn is_truthy(value: Option<&Value>) -> bool {
    value.is_some_and(py::truthy)
}

fn length_secs(value: Option<&Value>) -> f64 {
    let micros = match value.filter(|v| py::truthy(v)) {
        Some(Value::Number(n)) => n
            .as_i64()
            .map(|i| i as f64)
            .or_else(|| n.as_f64().map(f64::trunc))
            .unwrap_or(0.0),
        Some(Value::String(s)) => py::int(s).map_or(0.0, |i| i as f64),
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        _ => 0.0,
    };
    micros / MICROS_PER_SECOND
}

#[must_use]
pub(super) fn track(meta: &Map<String, Value>) -> Track {
    let artist = match meta.get("xesam:artist").filter(|v| py::truthy(v)) {
        Some(Value::Array(names)) => names
            .iter()
            .map(|x| str_of(Some(x)))
            .collect::<Vec<_>>()
            .join(", "),
        Some(v) => str_of(Some(v)),
        None => String::new(),
    };
    let or_empty = |k: &str| {
        if is_truthy(meta.get(k)) {
            str_of(meta.get(k))
        } else {
            String::new()
        }
    };
    let url = or_empty("xesam:url");
    let mut title = or_empty("xesam:title");
    if title.is_empty() && !url.is_empty() {
        title = text::url_file_name(&url);
    }
    Track {
        title,
        artist,
        album: or_empty("xesam:album"),
        length: length_secs(meta.get("mpris:length")),
        art: or_empty("mpris:artUrl"),
        url,
    }
}

#[derive(Clone, Debug)]
pub(super) struct Files {
    pub choice: PathBuf,
    pub known: PathBuf,
    pub clock: PathBuf,
}

impl Files {
    #[must_use]
    pub(super) fn in_dir(dir: &Path) -> Files {
        Files {
            choice: dir.join("mars-media-player"),
            known: dir.join("mars-media-tracks.json"),
            clock: dir.join("mars-media-clock.json"),
        }
    }
}

#[must_use]
fn read_choice(files: &Files) -> String {
    fs::read_to_string(&files.choice)
        .map(|s| py::strip(&s).to_string())
        .unwrap_or_default()
}

fn write_shared_file(path: &Path, contents: &str) {
    if let Err(e) = fs::write(path, contents) {
        log::warn!("media: writing {}: {e}", path.display());
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Clock {
    key: String,
    pos: f64,
    at: f64,
    playing: bool,
    rep: Option<f64>,
    rep_at: f64,
    lost: bool,
    ask_at: f64,
}

impl Clock {
    fn fresh(key: String, reported: Option<f64>, playing: bool, now: f64) -> Clock {
        Clock {
            key,
            pos: reported.unwrap_or(0.0),
            at: now,
            playing,
            rep: reported,
            rep_at: now,
            lost: false,
            ask_at: 0.0,
        }
    }

    fn still_good(&self, key: &str, playing: bool, now: f64) -> bool {
        self.key == key && self.playing == playing && now < self.ask_at
    }

    fn estimate(&self, playing: bool, length: f64, now: f64) -> Option<f64> {
        if self.rep.is_none() && length == 0.0 {
            return None;
        }
        let since = if playing { now - self.at } else { 0.0 };
        Some(within_track(self.pos + since, length))
    }

    fn heard(&mut self, reported: Option<f64>, now: f64) {
        self.rep = reported;
        self.rep_at = now;
        self.lost = false;
    }

    fn lost_track_at(&mut self, reported: f64, now: f64) {
        self.rep = Some(reported);
        self.rep_at = now;
        self.lost = true;
    }

    fn moved_to(&self, reported: f64) -> bool {
        self.rep
            .is_none_or(|old| (reported - old).abs() > REPORT_MOVED_SECS)
    }

    fn take_reading(
        &mut self,
        reported: Option<f64>,
        playing: bool,
        length: f64,
        now: f64,
    ) -> Option<f64> {
        let since = if self.playing { now - self.at } else { 0.0 };
        let mut estimate = self.pos + since;
        let mut sample_again = SAMPLE_EVERY_SECS;
        let played_again_from_end =
            playing && !self.playing && length != 0.0 && self.pos >= length - REPLAY_NEAR_END_SECS;
        let position = if played_again_from_end {
            self.heard(reported, now);
            0.0
        } else {
            match reported {
                None if length == 0.0 => return None,
                None => estimate,
                Some(r)
                    if self.moved_to(r) && r < DROPPED_TO_SECS && estimate > DROPPED_FROM_SECS =>
                {
                    self.lost_track_at(r, now);
                    sample_again = RECHECK_LOST_SECS;
                    estimate
                }
                Some(r) if self.moved_to(r) => {
                    self.heard(Some(r), now);
                    r
                }
                Some(r) => {
                    let frozen = now - self.rep_at > FROZEN_AFTER_SECS;
                    if playing && self.playing && !self.lost && frozen {
                        self.lost = true;
                        estimate = self.rep.unwrap_or(0.0) + (now - self.rep_at);
                    }
                    if self.lost { estimate } else { r }
                }
            }
        };
        let position = within_track(position, length);
        self.pos = position;
        self.at = now;
        self.playing = playing;
        self.ask_at = now + sample_again;
        Some(position)
    }
}

fn within_track(position: f64, length: f64) -> f64 {
    if length == 0.0 {
        position
    } else {
        position.min(length)
    }
}

pub(super) struct Players {
    pub files: Files,
    order: Vec<String>,
    by_instance: HashMap<String, Player>,
    pub chosen: String,
    started: HashMap<String, f64>,
    tracks: HashMap<String, Track>,
    known: Map<String, Value>,
    known_loaded: bool,
    clocks: Option<BTreeMap<String, Clock>>,
    resample: HashSet<String>,
}

impl Players {
    #[must_use]
    pub(super) fn new(files: Files) -> Players {
        let chosen = read_choice(&files);
        Players {
            files,
            order: Vec::new(),
            by_instance: HashMap::new(),
            chosen,
            started: HashMap::new(),
            tracks: HashMap::new(),
            known: Map::new(),
            known_loaded: false,
            clocks: None,
            resample: HashSet::new(),
        }
    }

    #[must_use]
    pub(super) fn all(&self) -> Vec<&Player> {
        self.order
            .iter()
            .filter_map(|i| self.by_instance.get(i))
            .collect()
    }

    #[must_use]
    pub(super) fn get(&self, instance: &str) -> Option<&Player> {
        self.by_instance.get(instance)
    }

    fn is_playing(&self, instance: &str) -> bool {
        self.get(instance)
            .is_some_and(|p| p.status == Status::Playing)
    }

    pub(super) fn start(&mut self, mut found: Vec<Player>, mono: f64) {
        found.sort_by(|a, b| a.instance.cmp(&b.instance));
        for player in found {
            self.manage(player, Arrival::AtStart, mono);
        }
    }

    pub(super) fn manage(&mut self, player: Player, arrival: Arrival, mono: f64) {
        let instance = player.instance.clone();
        let playing = player.status == Status::Playing;
        self.order.retain(|i| *i != instance);
        self.order.insert(0, instance.clone());
        self.by_instance.insert(instance.clone(), player);
        if playing {
            self.started.insert(instance.clone(), mono);
            if arrival == Arrival::WhileRunning {
                self.choose(&instance);
            }
        }
    }

    pub(super) fn vanished(&mut self, instance: &str) {
        self.order.retain(|i| i != instance);
        self.by_instance.remove(instance);
        self.started.remove(instance);
        self.tracks.remove(instance);
        self.resample.remove(instance);
        if self.known.remove(instance).is_some() {
            self.save_known();
        }
        let had_clock = self
            .clocks
            .as_mut()
            .is_some_and(|c| c.remove(instance).is_some());
        if had_clock {
            self.save_clock();
        }
    }

    pub(super) fn metadata(&mut self, instance: &str, meta: Map<String, Value>) {
        if let Some(p) = self.by_instance.get_mut(instance) {
            p.meta = meta;
        }
        self.tracks.remove(instance);
        self.resample.insert(instance.to_string());
    }

    pub(super) fn status(&mut self, instance: &str, status: Status, mono: f64) {
        if let Some(p) = self.by_instance.get_mut(instance) {
            p.status = status;
        }
        self.resample.insert(instance.to_string());
        if status == Status::Playing {
            self.started.insert(instance.to_string(), mono);
            self.choose(instance);
        }
    }

    pub(super) fn can(&mut self, instance: &str, can: Can) {
        if let Some(p) = self.by_instance.get_mut(instance) {
            p.can = can;
        }
    }

    pub(super) fn choice_file(&mut self) -> bool {
        let instance = read_choice(&self.files);
        if instance.is_empty()
            || instance == self.chosen
            || !self.shown().iter().any(|p| p.instance == instance)
        {
            return false;
        }
        self.chosen = instance;
        true
    }

    pub(super) fn pick(&mut self, instance: &str) -> bool {
        if !self.shown().iter().any(|p| p.instance == instance) {
            return false;
        }
        self.choose(instance);
        true
    }

    pub(super) fn seeked_to(&mut self, instance: &str, position: f64, now: f64) {
        if let Some(clock) = self.clocks().get_mut(instance) {
            clock.pos = position;
            clock.at = now;
            clock.ask_at = now + SAMPLE_EVERY_SECS;
        }
        self.save_clock();
    }

    pub(super) fn track(&mut self, instance: &str) -> Option<Track> {
        self.cached_track(instance).cloned()
    }

    fn cached_track(&mut self, instance: &str) -> Option<&Track> {
        if !self.tracks.contains_key(instance) {
            let fresh = track(&self.by_instance.get(instance)?.meta);
            let remembered = self.remembered(instance, fresh);
            self.tracks.insert(instance.to_string(), remembered);
        }
        self.tracks.get(instance)
    }

    fn load_known(&mut self) {
        let saved: Map<String, Value> = fs::read_to_string(&self.files.known)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        self.known = saved
            .into_iter()
            .filter(|(k, _)| self.by_instance.contains_key(k))
            .collect();
        self.known_loaded = true;
    }

    fn remembered(&mut self, instance: &str, mut info: Track) -> Track {
        let key = info.key();
        if !self.known_loaded {
            self.load_known();
        }
        let mut seen = self
            .known
            .get(instance)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        if seen.get("key").and_then(Value::as_str) != Some(key.as_str()) {
            seen = Map::new();
            seen.insert("key".into(), key.into());
        }
        let before = seen.clone();
        if !info.art.is_empty() {
            seen.insert("art".into(), info.art.clone().into());
        } else if is_truthy(seen.get("art")) {
            info.art = str_of(seen.get("art"));
        }
        if info.length != 0.0 {
            seen.insert("length".into(), info.length.into());
        } else if is_truthy(seen.get("length")) {
            info.length = seen.get("length").and_then(Value::as_f64).unwrap_or(0.0);
        }
        if info.art.is_empty() {
            info.art = text::youtube_thumb(&info.url);
        }
        if seen != before || !self.known.contains_key(instance) {
            self.known.insert(instance.to_string(), Value::Object(seen));
            self.save_known();
        }
        info
    }

    fn save_known(&self) {
        match serde_json::to_string(&self.known) {
            Ok(text) => write_shared_file(&self.files.known, &text),
            Err(e) => log::warn!("media: the known players file: {e}"),
        }
    }

    pub(super) fn showable(&mut self, instance: &str) -> bool {
        let Some(p) = self.by_instance.get(instance) else {
            return false;
        };
        matches!(p.status, Status::Playing | Status::Paused)
            && self
                .cached_track(instance)
                .is_some_and(|t| !t.title.is_empty())
    }

    pub(super) fn shown(&mut self) -> Vec<Player> {
        let order = mem::take(&mut self.order);
        let keep: Vec<&String> = order.iter().filter(|i| self.showable(i)).collect();
        let shown = keep
            .into_iter()
            .filter_map(|i| self.by_instance.get(i).cloned())
            .collect();
        self.order = order;
        shown
    }

    fn most_recently_started(&self, players: &[Player]) -> Option<usize> {
        let rank = |p: &Player| {
            let started = self.started.get(&p.instance).copied().unwrap_or(0.0);
            (p.status == Status::Playing, started)
        };
        let mut best: Option<usize> = None;
        for (at, player) in players.iter().enumerate() {
            let ranks_higher = best.is_none_or(|b| {
                let (playing, started) = rank(player);
                let (best_playing, best_started) = rank(&players[b]);
                match playing.cmp(&best_playing) {
                    Ordering::Greater => true,
                    Ordering::Equal => started > best_started,
                    Ordering::Less => false,
                }
            });
            if ranks_higher {
                best = Some(at);
            }
        }
        best
    }

    pub(super) fn current(&mut self) -> Option<Player> {
        let mut players = self.shown();
        if let Some(at) = players.iter().position(|p| p.instance == self.chosen) {
            return Some(players.swap_remove(at));
        }
        let best = players.swap_remove(self.most_recently_started(&players)?);
        self.choose(&best.instance);
        Some(best)
    }

    fn choose(&mut self, instance: &str) {
        if instance == self.chosen {
            return;
        }
        self.chosen = instance.to_string();
        write_shared_file(&self.files.choice, instance);
    }

    fn clocks(&mut self) -> &mut BTreeMap<String, Clock> {
        let players = &self.by_instance;
        let file = &self.files.clock;
        self.clocks.get_or_insert_with(|| {
            let saved: Map<String, Value> = fs::read_to_string(file)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            saved
                .into_iter()
                .filter(|(instance, _)| players.contains_key(instance))
                .filter_map(|(instance, clock)| {
                    Some((instance, serde_json::from_value(clock).ok()?))
                })
                .collect()
        })
    }

    pub(super) fn save_clock(&self) {
        let none_yet = BTreeMap::new();
        let clocks = self.clocks.as_ref().unwrap_or(&none_yet);
        match serde_json::to_string(clocks) {
            Ok(text) => write_shared_file(&self.files.clock, &text),
            Err(e) => log::warn!("media: the clock file: {e}"),
        }
    }

    pub(super) fn would_ask(&mut self, instance: &str, now: f64) -> bool {
        let Some(info) = self.track(instance) else {
            return false;
        };
        let playing = self.is_playing(instance);
        !self
            .clocks()
            .get(instance)
            .is_some_and(|c| c.still_good(&info.key(), playing, now))
    }

    pub(super) fn position(&mut self, instance: &str, reading: Reading, now: f64) -> Option<f64> {
        let info = self.track(instance)?;
        let playing = self.is_playing(instance);
        let key = info.key();
        let clock = self.clocks().get(instance).cloned();
        let reported = match reading {
            Reading::Estimate => {
                if let Some(clock) = &clock
                    && clock.still_good(&key, playing, now)
                {
                    return clock.estimate(playing, info.length, now);
                }
                None
            }
            Reading::Asked(answer) => answer,
            Reading::Seeked(position) => Some(position),
        };
        let mut clock = clock
            .filter(|c| c.key == key)
            .unwrap_or_else(|| Clock::fresh(key, reported, playing, now));
        let position = clock.take_reading(reported, playing, info.length, now)?;
        self.clocks().insert(instance.to_string(), clock);
        Some(position)
    }

    pub(super) fn on_seeked(&mut self, instance: &str, position_us: i64, now: f64) {
        let reported = position_us as f64 / MICROS_PER_SECOND;
        self.position(instance, Reading::Seeked(reported), now);
        self.save_clock();
    }

    pub(super) fn take_resample(&mut self) -> Vec<String> {
        let due = self
            .order
            .iter()
            .filter(|i| self.resample.contains(*i))
            .cloned()
            .collect();
        self.resample.clear();
        due
    }
}
