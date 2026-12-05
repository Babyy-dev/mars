use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};
use sha1::{Digest, Sha1};

use super::shelf;
use super::sponsor::{self, Cut, music_length, to_video};
use super::text::{self, Names};
use super::unicode;
use crate::util::py;
use mars_fetch::http::{Http, HttpErr, Quoting, hex, quote};

const LRCLIB: &str = "https://lrclib.net/api/";
const NETEASE: &str = "https://music.163.com/api/";
pub(super) const LYRICS_LEAD_SECS: f64 = 0.25;
const LENGTH_SLACK_SECS: f64 = 4.0;
const MISS_RETRY_SECS: f64 = 24.0 * 3600.0;
const CACHE_VERSION: i64 = 5;
const CACHE_LENGTH_STEP_SECS: f64 = 5.0;
const LINES_AGREE_SECS: f64 = 0.75;
const VERSION_SLACK_SECS: f64 = 15.0;
const VERSION_MISSING: f64 = 0.4;
const VERSION_SHARED: f64 = 0.3;
const EVEN_LINES_TRUSTED: f64 = 0.25;
const EVEN_SPREAD_SECS: f64 = 0.002;
const EVEN_MIN_WORDS: usize = 3;
const BREAK_SECS: f64 = 6.0;
const VOCABULARY_MIN_LETTERS: usize = 3;
const NETEASE_ARTIST_MIN_LETTERS: usize = 2;
const LRCLIB_ARTIST_MIN_LETTERS: usize = 3;
const NETEASE_TRIES: usize = 2;
const INTRO_STARTS_WITHIN_SECS: f64 = 1.0;
const SUNG_BEFORE_INTRO_END_SECS: f64 = 0.5;
const SUNG_INSIDE_CUT_SECS: f64 = 0.5;
const SUNG_PAST_END_SECS: f64 = 1.0;
const MS_PER_SECOND: f64 = 1000.0;

static CREDIT_CJK: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^\s*[\x{3400}-\x{9fff}][^:：]{0,12}[:：]"));
static CREDIT_LABEL: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^\s*(?:[\p{L}\p{N}_&'/.()\-]+\s+){0,3}[\p{L}\p{N}_&'/.()\-]+\s*(?::(?:\s|$)|：)")
});
static BRACKETS: LazyLock<Regex> = LazyLock::new(|| pattern(r"\s*[(\[].*?[)\]]"));
static DASH_TAIL: LazyLock<Regex> = LazyLock::new(|| pattern(r"\s+-\s+.*$"));
static YRC_HEAD: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\[(\d+),(\d+)\]"));
static YRC_WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"\((\d+),(\d+),-?\d+\)"));
static SPACE_BEFORE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\s+([',.!?;:)\]])"));
static SPACE_AFTER: LazyLock<Regex> = LazyLock::new(|| pattern(r"([(\[¿¡])\s+"));
static PARENTHESES: LazyLock<Regex> = LazyLock::new(|| pattern(r"\([^)]*\)"));
static LRC_STAMP: LazyLock<Regex> = LazyLock::new(|| pattern(r"\[(\d+):(\d+(?:\.\d+)?)\]"));
static LRC_TAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"\[[^\]]*\]"));
static SPACES: LazyLock<Regex> = LazyLock::new(|| pattern(r"\s+"));
static FIRST_ARTIST: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)\s*,\s*|\s+(?:x|y|&|and|feat\.?|ft\.?)\s+"));
static ARTIST_NAMES: LazyLock<Regex> = LazyLock::new(|| pattern(r"\s*(?:,|;|&|•|\band\b)\s*"));

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("a valid pattern")
}

#[derive(Debug)]
struct Fail(pub String);

impl From<HttpErr> for Fail {
    fn from(e: HttpErr) -> Fail {
        Fail(format!("{e:?}"))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Word {
    pub start: f64,
    pub duration: f64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct TimedLine {
    pub start: f64,
    pub words: Vec<Word>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Line {
    pub at: f64,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Timing {
    Words,
    LinesOnly,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct FoundLyrics {
    pub lyrics: Option<Value>,
    pub cuts: Vec<Cut>,
}

pub(super) struct Track<'a> {
    pub names: Names<'a>,
    pub length: f64,
}

fn int_or_zero(digits: &str) -> i64 {
    py::int(digits).unwrap_or(0)
}

fn ms_to_secs(digits: &str) -> f64 {
    int_or_zero(digits) as f64 / MS_PER_SECOND
}

#[must_use]
pub(super) fn song_name(title: &str) -> String {
    let title = BRACKETS.replace_all(title, "");
    let title = DASH_TAIL.replace_all(&title, "");
    unicode::casefold(&title)
        .chars()
        .filter(|c| unicode::alnum(*c))
        .collect()
}

#[must_use]
pub(super) fn credit(line: &str) -> bool {
    CREDIT_CJK.is_match(line) || CREDIT_LABEL.is_match(line)
}

fn line_text(words: &[Word]) -> String {
    let joined: String = words.iter().map(|w| w.text.as_str()).collect();
    py::strip(&joined).to_string()
}

fn yrc_words(stamped: &str) -> Vec<Word> {
    let stamps: Vec<_> = YRC_WORD.captures_iter(stamped).collect();
    let mut words = Vec::new();
    for (i, stamp) in stamps.iter().enumerate() {
        let start = stamp.get(0).expect("a match has its whole").end();
        let end = stamps.get(i + 1).map_or(stamped.len(), |next| {
            next.get(0).expect("a match has its whole").start()
        });
        let text = &stamped[start..end];
        if !text.is_empty() {
            words.push(Word {
                start: ms_to_secs(&stamp[1]),
                duration: ms_to_secs(&stamp[2]),
                text: text.to_string(),
            });
        }
    }
    words
}

#[must_use]
pub(super) fn parse_yrc(source: &str) -> Vec<TimedLine> {
    let mut lines = Vec::new();
    for raw in py::splitlines(source) {
        let Some(head) = YRC_HEAD.captures(raw) else {
            continue;
        };
        let head_end = head.get(0).expect("a match has its whole").end();
        let words = yrc_words(&raw[head_end..]);
        let text = line_text(&words);
        if !text.is_empty() && !credit(&text) {
            lines.push(TimedLine {
                start: ms_to_secs(&head[1]),
                words,
            });
        }
    }
    lines
}

#[must_use]
pub(super) fn spread_evenly(words: &[Word]) -> bool {
    if words.len() < EVEN_MIN_WORDS {
        return false;
    }
    let longest = words.iter().map(|w| w.duration).fold(f64::MIN, f64::max);
    let shortest = words.iter().map(|w| w.duration).fold(f64::MAX, f64::min);
    longest - shortest <= EVEN_SPREAD_SECS
}

#[must_use]
pub(super) fn tidy(line: &str) -> String {
    let line = SPACE_BEFORE.replace_all(line, "$1");
    py::strip(&SPACE_AFTER.replace_all(&line, "$1")).to_string()
}

#[must_use]
pub(super) fn parse_lrc(source: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    for raw in py::splitlines(source) {
        let text = py::strip(&LRC_TAG.replace_all(raw, "")).to_string();
        for stamp in LRC_STAMP.captures_iter(raw) {
            let seconds = py::float(&stamp[2]).unwrap_or(0.0);
            lines.push(Line {
                at: int_or_zero(&stamp[1]) as f64 * 60.0 + seconds,
                text: text.clone(),
            });
        }
    }
    lines.sort_by(|a, b| a.at.total_cmp(&b.at).then_with(|| a.text.cmp(&b.text)));
    lines
}

#[must_use]
pub(super) fn sung(lines: &[TimedLine]) -> Vec<String> {
    lines
        .iter()
        .map(|line| line_text(&line.words))
        .filter(|text| !text.is_empty())
        .collect()
}

pub(super) fn vocabulary<'a>(lines: impl IntoIterator<Item = &'a str>) -> HashSet<String> {
    let mut words = HashSet::new();
    for line in lines {
        let line = unicode::nfkd(&PARENTHESES.replace_all(&unicode::casefold(line), ""));
        for word in py::split(&line) {
            let word: String = word.chars().filter(|c| unicode::alnum(*c)).collect();
            if word.chars().count() >= VOCABULARY_MIN_LETTERS {
                words.insert(word);
            }
        }
    }
    words
}

#[must_use]
pub(super) fn another_version(lrc: &[Line], theirs: &[TimedLine]) -> bool {
    let ours = vocabulary(lrc.iter().map(|l| l.text.as_str()));
    let sung = sung(theirs);
    let words = vocabulary(sung.iter().map(String::as_str));
    if ours.is_empty() || words.is_empty() {
        return false;
    }
    let shared = words.intersection(&ours).count() as f64 / words.len() as f64;
    shared >= VERSION_SHARED && 1.0 - shared >= VERSION_MISSING
}

fn median_gap(timed: &[TimedLine], times: &[f64], place: impl Fn(f64) -> f64) -> f64 {
    let mut gaps: Vec<f64> = timed
        .iter()
        .map(|line| {
            times
                .iter()
                .map(|t| (place(line.start) - t).abs())
                .fold(f64::INFINITY, f64::min)
        })
        .collect();
    gaps.sort_by(f64::total_cmp);
    gaps[gaps.len() / 2]
}

#[must_use]
pub(super) fn lines_agree(lrc: &[Line], timed: &[TimedLine], cuts: &[Cut]) -> bool {
    let times: Vec<f64> = lrc
        .iter()
        .filter(|l| !l.text.is_empty())
        .map(|l| l.at)
        .collect();
    if times.is_empty() || timed.is_empty() {
        return false;
    }
    median_gap(timed, &times, |t| t) <= LINES_AGREE_SECS
        || (!cuts.is_empty()
            && median_gap(timed, &times, |t| to_video(t, cuts)) <= LINES_AGREE_SECS)
}

#[must_use]
pub(super) fn squash(line: &str) -> String {
    SPACES
        .replace_all(&unicode::casefold(line), "")
        .into_owned()
}

#[must_use]
fn respace(words: &[Word], line: &str) -> Vec<Word> {
    let chars: Vec<char> = line.chars().collect();
    let mut spaced = Vec::new();
    let mut from = 0;
    for word in words {
        let mut to = from;
        let mut letters = squash(&word.text).chars().count();
        while to < chars.len() && letters > 0 {
            if !unicode::space(chars[to]) {
                letters -= 1;
            }
            to += 1;
        }
        while to < chars.len() && unicode::space(chars[to]) {
            to += 1;
        }
        spaced.push(Word {
            text: chars[from..to].iter().collect(),
            ..word.clone()
        });
        from = to;
    }
    spaced
}

fn words_json(words: &[Word]) -> Value {
    Value::Array(
        words
            .iter()
            .map(|w| json!([w.start, w.duration, w.text]))
            .collect(),
    )
}

#[must_use]
pub(super) fn word_rows(timed: &[TimedLine], duration: f64, lrc: &[Line], timing: Timing) -> Value {
    let mut synced = Vec::new();
    let mut words = Vec::new();
    for (n, line) in timed.iter().enumerate() {
        let mut line_words = &line.words;
        let respaced;
        let mut text = line_text(line_words);
        if let Some(same) = lrc.iter().find(|l| squash(&l.text) == squash(&text)) {
            let spaced = py::strip(&same.text).to_string();
            respaced = respace(line_words, &spaced);
            line_words = &respaced;
            text = spaced;
        }
        synced.push(json!([line.start, text]));
        words.push(if timing == Timing::Words && !spread_evenly(line_words) {
            words_json(line_words)
        } else {
            Value::Null
        });
        let end = line_words
            .iter()
            .map(|w| w.start + w.duration)
            .fold(f64::MIN, f64::max);
        let next_start = timed.get(n + 1).map(|next| next.start);
        if timing == Timing::Words && next_start.is_some_and(|next| next - end >= BREAK_SECS) {
            synced.push(json!([end, ""]));
            words.push(Value::Null);
        }
    }
    json!({"synced": synced, "words": words, "duration": duration})
}

#[must_use]
pub(super) fn synced_of(lyrics: &Value) -> Vec<Line> {
    let Some(lines) = lyrics.get("synced").and_then(Value::as_array) else {
        return Vec::new();
    };
    lines
        .iter()
        .map(|l| Line {
            at: l[0].as_f64().unwrap_or(0.0),
            text: l[1].as_str().unwrap_or("").to_string(),
        })
        .collect()
}

fn get_json(http: &dyn Http, url: &str) -> Result<Value, Fail> {
    let body = http.get(url)?;
    serde_json::from_slice(&body).map_err(|e| Fail(format!("json: {e}")))
}

fn netease(http: &dyn Http, path: &str, query: &[(&str, String)]) -> Result<Value, Fail> {
    let query: Vec<String> = query
        .iter()
        .map(|(k, v)| format!("{}={}", quote(k, Quoting::Form), quote(v, Quoting::Form)))
        .collect();
    get_json(http, &format!("{NETEASE}{path}?{}", query.join("&")))
}

#[derive(Clone, Debug)]
struct Version {
    pub id: i64,
    pub length: f64,
    pub artists: Vec<String>,
}

fn version_of(song: &Value) -> Result<Version, Fail> {
    let id = song
        .get("id")
        .and_then(Value::as_i64)
        .ok_or_else(|| Fail("song without an id".into()))?;
    let length = song.get("duration").and_then(Value::as_f64).unwrap_or(0.0) / MS_PER_SECOND;
    let artists = song
        .get("artists")
        .and_then(Value::as_array)
        .map(|artists| {
            artists
                .iter()
                .map(|a| {
                    a.get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_lowercase()
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Version {
        id,
        length,
        artists,
    })
}

fn netease_versions(http: &dyn Http, artist: &str, title: &str) -> Result<Vec<Version>, Fail> {
    let search = py::strip(&format!("{artist} {title}")).to_string();
    let found = netease(
        http,
        "search/get",
        &[("s", search), ("type", "1".into()), ("limit", "10".into())],
    )?;
    let want = song_name(title);
    let songs = found
        .get("result")
        .filter(|r| py::truthy(r))
        .and_then(|r| r.get("songs"))
        .and_then(Value::as_array);
    songs
        .into_iter()
        .flatten()
        .filter(|song| song_name(song.get("name").and_then(Value::as_str).unwrap_or("")) == want)
        .map(version_of)
        .collect()
}

#[derive(Clone, Debug)]
struct SongLines {
    lines: Vec<TimedLine>,
    timing: Timing,
}

struct WordTimed {
    lines: Vec<TimedLine>,
    duration: f64,
    named: bool,
}

fn fits(length: f64, targets: &[f64], slack: f64) -> bool {
    targets.iter().any(|t| (length - t).abs() <= slack)
}

fn nearest_miss(length: f64, targets: &[f64]) -> f64 {
    targets
        .iter()
        .map(|t| (length - t).abs())
        .fold(f64::INFINITY, f64::min)
}

struct Wanted {
    artist: String,
    title: String,
    said: String,
    targets: Vec<f64>,
}

impl Wanted {
    fn lrclib_artists_named(&self, result: &Value) -> usize {
        let artists = result
            .get("artistName")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_lowercase();
        let named: HashSet<&str> = ARTIST_NAMES
            .split(&artists)
            .filter(|n| n.chars().count() > LRCLIB_ARTIST_MIN_LETTERS && self.said.contains(n))
            .collect();
        named.len()
    }

    fn length_miss(&self, result: &Value) -> f64 {
        let duration = result
            .get("duration")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        if self.targets.is_empty() {
            0.0
        } else {
            nearest_miss(duration, &self.targets)
        }
    }

    fn netease_named(&self, artist: &str) -> bool {
        artist.chars().count() > NETEASE_ARTIST_MIN_LETTERS && self.said.contains(artist)
    }
}

struct NetEase<'a> {
    http: &'a dyn Http,
    wanted: &'a Wanted,
    lines_by_song: HashMap<i64, SongLines>,
}

impl NetEase<'_> {
    fn song_lines(&mut self, id: i64) -> Result<SongLines, Fail> {
        if let Some(hit) = self.lines_by_song.get(&id) {
            return Ok(hit.clone());
        }
        let found = netease(
            self.http,
            "song/lyric",
            &[
                ("id", id.to_string()),
                ("lv", "1".into()),
                ("yv", "1".into()),
            ],
        )?;
        let lyric = |kind: &str| {
            found
                .get(kind)
                .filter(|v| py::truthy(v))
                .and_then(|v| v.get("lyric"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let lines = parse_yrc(&lyric("yrc"));
        let evens = lines.iter().filter(|l| spread_evenly(&l.words)).count();
        let song = if !lines.is_empty() && evens as f64 <= EVEN_LINES_TRUSTED * lines.len() as f64 {
            SongLines {
                lines,
                timing: Timing::Words,
            }
        } else {
            SongLines {
                lines: lines_only(&lyric("lrc")),
                timing: Timing::LinesOnly,
            }
        };
        self.lines_by_song.insert(id, song.clone());
        Ok(song)
    }

    fn word_timed(&mut self, versions: &[Version]) -> Result<Option<WordTimed>, Fail> {
        let artist = self.wanted.artist.to_lowercase();
        let mut songs: Vec<(bool, &Version)> = versions
            .iter()
            .filter(|v| fits(v.length, &self.wanted.targets, LENGTH_SLACK_SECS))
            .map(|v| {
                let named = v.artists.iter().any(|a| {
                    self.wanted.netease_named(a)
                        || (a.chars().count() > NETEASE_ARTIST_MIN_LETTERS
                            && artist.contains(a.as_str()))
                });
                (named, v)
            })
            .collect();
        songs.sort_by(|(a_named, a), (b_named, b)| {
            b_named
                .cmp(a_named)
                .then(a.id.cmp(&b.id))
                .then(a.length.total_cmp(&b.length))
        });
        for (named, version) in songs.into_iter().take(NETEASE_TRIES) {
            let song = self.song_lines(version.id)?;
            if song.timing == Timing::Words {
                return Ok(Some(WordTimed {
                    lines: song.lines,
                    duration: version.length,
                    named,
                }));
            }
        }
        Ok(None)
    }

    fn by_all_artists<'v>(&self, versions: &'v [Version]) -> Option<&'v Version> {
        let targets = &self.wanted.targets;
        let mut named: Vec<&Version> = versions
            .iter()
            .filter(|v| {
                !targets.is_empty()
                    && !v.artists.is_empty()
                    && v.artists.iter().all(|a| self.wanted.netease_named(a))
                    && fits(v.length, targets, VERSION_SLACK_SECS)
            })
            .collect();
        named.sort_by(|a, b| {
            Reverse(a.artists.len())
                .cmp(&Reverse(b.artists.len()))
                .then(nearest_miss(a.length, targets).total_cmp(&nearest_miss(b.length, targets)))
                .then(a.id.cmp(&b.id))
                .then(a.length.total_cmp(&b.length))
                .then(a.artists.cmp(&b.artists))
        });
        named.first().copied()
    }

    fn other_version(
        &mut self,
        lyrics: Option<&Value>,
        versions: &[Version],
        cuts: &[Cut],
    ) -> Result<Option<Value>, Fail> {
        let lrc = lyrics.map(synced_of).unwrap_or_default();
        if lrc.is_empty() {
            return Ok(None);
        }
        let Some(version) = self.by_all_artists(versions) else {
            return Ok(None);
        };
        let song = self.song_lines(version.id)?;
        if lines_agree(&lrc, &song.lines, cuts) || !another_version(&lrc, &song.lines) {
            return Ok(None);
        }
        let fit = fits(version.length, &self.wanted.targets, LENGTH_SLACK_SECS);
        log::info!(
            "lyrics: LRCLIB's sync is another version than {}'s; NetEase's shown {}",
            version.artists.join(" & "),
            if fit { "synced" } else { "plain" }
        );
        Ok(Some(if fit {
            word_rows(&song.lines, version.length, &[], song.timing)
        } else {
            json!({"plain": sung(&song.lines)})
        }))
    }

    fn better_lyrics(
        &mut self,
        lyrics: Option<&Value>,
        cuts: &[Cut],
    ) -> Result<Option<Value>, Fail> {
        let versions = netease_versions(self.http, &self.wanted.artist, &self.wanted.title)?;
        if let Some(other) = self.other_version(lyrics, &versions, cuts)? {
            return Ok(Some(other));
        }
        let found = self.word_timed(&versions)?;
        Ok(with_words(lyrics.cloned(), found, cuts))
    }
}

fn lines_only(lrc: &str) -> Vec<TimedLine> {
    parse_lrc(lrc)
        .into_iter()
        .filter(|l| !l.text.is_empty() && !credit(&l.text))
        .map(|l| TimedLine {
            start: l.at,
            words: vec![Word {
                start: l.at,
                duration: 0.0,
                text: tidy(&l.text),
            }],
        })
        .collect()
}

fn with_words(lyrics: Option<Value>, found: Option<WordTimed>, cuts: &[Cut]) -> Option<Value> {
    let Some(found) = found else {
        return lyrics;
    };
    let lrc = lyrics.as_ref().map(synced_of).unwrap_or_default();
    let trusted = if lrc.is_empty() {
        found.named
    } else {
        lines_agree(&lrc, &found.lines, cuts)
    };
    if !trusted {
        return lyrics;
    }
    Some(word_rows(&found.lines, found.duration, &lrc, Timing::Words))
}

fn lrclib(http: &dyn Http, query: &[(&str, &str)]) -> Result<Vec<Value>, Fail> {
    let query: Vec<String> = query
        .iter()
        .map(|(k, v)| format!("{k}={}", quote(v, Quoting::Path)))
        .collect();
    match http.get(&format!("{LRCLIB}search?{}", query.join("&"))) {
        Ok(body) => match serde_json::from_slice(&body) {
            Ok(Value::Array(results)) => Ok(results),
            Ok(_) => Ok(Vec::new()),
            Err(e) => Err(Fail(format!("json: {e}"))),
        },
        Err(HttpErr::Status(404)) => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

fn search_lrclib(http: &dyn Http, wanted: &Wanted) -> Result<Vec<Value>, Fail> {
    let (artist, title) = (wanted.artist.as_str(), wanted.title.as_str());
    let mut results = if artist.is_empty() {
        Vec::new()
    } else {
        lrclib(http, &[("track_name", title), ("artist_name", artist)])?
    };
    if results.is_empty() && !artist.is_empty() {
        let first = FIRST_ARTIST.split(artist).next().unwrap_or("");
        if first != artist {
            results = lrclib(http, &[("track_name", title), ("artist_name", first)])?;
        }
    }
    if results.is_empty() {
        let everything = py::strip(&format!("{artist} {title}")).to_string();
        results = lrclib(http, &[("q", &everything)])?;
    }
    if results.is_empty() && !artist.is_empty() {
        results = lrclib(http, &[("track_name", title)])?
            .into_iter()
            .filter(|r| {
                let duration = r.get("duration").and_then(Value::as_f64).unwrap_or(0.0);
                fits(duration, &wanted.targets, LENGTH_SLACK_SECS)
                    || wanted.lrclib_artists_named(r) > 0
            })
            .collect();
    }
    Ok(results)
}

fn lrclib_lyrics(wanted: &Wanted, results: &[Value]) -> Option<Value> {
    let mut synced: Vec<&Value> = results
        .iter()
        .filter(|r| {
            r.get("syncedLyrics").is_some_and(py::truthy)
                && wanted.length_miss(r) <= LENGTH_SLACK_SECS
        })
        .collect();
    synced.sort_by(|a, b| {
        wanted
            .lrclib_artists_named(b)
            .cmp(&wanted.lrclib_artists_named(a))
            .then(wanted.length_miss(a).total_cmp(&wanted.length_miss(b)))
    });
    if let Some(best) = synced.first() {
        let lines: Vec<Value> = parse_lrc(best["syncedLyrics"].as_str().unwrap_or(""))
            .into_iter()
            .map(|l| json!([l.at, l.text]))
            .collect();
        let duration = best
            .get("duration")
            .filter(|d| py::truthy(d))
            .cloned()
            .unwrap_or(json!(0));
        return Some(json!({"synced": lines, "duration": duration}));
    }
    let mut by_named: Vec<&Value> = results.iter().collect();
    by_named.sort_by_key(|r| Reverse(wanted.lrclib_artists_named(r)));
    let plain = by_named
        .iter()
        .find(|r| r.get("plainLyrics").is_some_and(py::truthy))
        .and_then(|r| r["plainLyrics"].as_str())
        .unwrap_or("");
    let plain = py::strip(plain);
    (!plain.is_empty()).then(|| json!({"plain": py::splitlines(plain)}))
}

#[must_use]
fn cache_key(artist: &str, title: &str, length: f64, music: Option<f64>) -> String {
    let text = format!(
        "{CACHE_VERSION}\n{artist}\n{title}\n{}\n{}",
        py::round(length / CACHE_LENGTH_STEP_SECS),
        py::round(music.unwrap_or(0.0) / CACHE_LENGTH_STEP_SECS)
    )
    .to_lowercase();
    let mut hasher = Sha1::new();
    hasher.update(text.as_bytes());
    hex(&hasher.finalize())
}

struct CacheHit(Option<Value>);

fn read_cache(file: &Path, now: f64) -> Option<CacheHit> {
    let hit: Value = serde_json::from_str(&fs::read_to_string(file).ok()?).ok()?;
    let lyrics = hit.get("lyrics").cloned().unwrap_or(Value::Null);
    let at = hit.get("at").and_then(Value::as_f64).unwrap_or(0.0);
    if !py::truthy(&lyrics) && now - at >= MISS_RETRY_SECS {
        return None;
    }
    Some(CacheHit((!lyrics.is_null()).then_some(lyrics)))
}

fn write_cache(file: &Path, lyrics: Option<&Value>, now: f64) {
    let dir = file.parent().expect("a cache file sits in its folder");
    let written = fs::create_dir_all(dir)
        .and_then(|()| fs::write(file, json!({"lyrics": lyrics, "at": now}).to_string()));
    if let Err(e) = written {
        log::warn!("media: caching lyrics in {}: {e}", file.display());
    }
}

struct Lookup<'a> {
    http: &'a dyn Http,
    now: f64,
    music: Option<f64>,
    cuts: &'a [Cut],
}

fn lyrics_file(cache: &Path, query: &text::SongQuery, length: f64, music: Option<f64>) -> PathBuf {
    cache.join("lyrics").join(format!(
        "{}.json",
        cache_key(&query.artist, &query.title, length, music)
    ))
}

fn fetch_lyrics(
    lookup: &Lookup,
    track: &Track,
    query: text::SongQuery,
    cached: &Path,
) -> Option<Value> {
    if let Some(CacheHit(lyrics)) = read_cache(cached, lookup.now) {
        return lyrics;
    }
    let text::SongQuery { artist, title } = query;
    let wanted = Wanted {
        said: format!("{} {}", track.names.title, track.names.artist).to_lowercase(),
        targets: [Some(track.length), lookup.music]
            .into_iter()
            .flatten()
            .filter(|t| *t != 0.0)
            .collect(),
        artist,
        title,
    };
    let results = match search_lrclib(lookup.http, &wanted) {
        Ok(results) => results,
        Err(Fail(e)) => {
            log::info!("lyrics lookup failed: {e}");
            return None;
        }
    };
    let lyrics = lrclib_lyrics(&wanted, &results);
    let mut netease = NetEase {
        http: lookup.http,
        wanted: &wanted,
        lines_by_song: HashMap::new(),
    };
    let lyrics = match netease.better_lyrics(lyrics.as_ref(), lookup.cuts) {
        Ok(better) => better,
        Err(Fail(e)) => {
            log::info!("word timings lookup failed: {e}");
            return lyrics;
        }
    };
    write_cache(cached, lyrics.as_ref(), lookup.now);
    lyrics
}

#[must_use]
pub(super) fn timed_to_video(lyrics: &Value, length: f64, cuts: &[Cut]) -> bool {
    let Some(first_cut) = cuts.first() else {
        return true;
    };
    let sung: Vec<f64> = synced_of(lyrics)
        .into_iter()
        .filter(|l| !l.text.is_empty())
        .map(|l| l.at)
        .collect();
    let (Some(first_sung), Some(last_sung)) = (sung.first(), sung.last()) else {
        return true;
    };
    let intro_end = if first_cut.start <= INTRO_STARTS_WITHIN_SECS {
        first_cut.end
    } else {
        0.0
    };
    let duration = lyrics
        .get("duration")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let music = music_length(length, cuts);
    let is_music_length = (duration - music).abs() <= LENGTH_SLACK_SECS
        && LENGTH_SLACK_SECS < (duration - length).abs();
    *first_sung >= intro_end - SUNG_BEFORE_INTRO_END_SECS
        && *last_sung <= length + SUNG_PAST_END_SECS
        && !is_music_length
        && !sung_inside_a_cut(&sung, cuts)
}

fn sung_inside_a_cut(sung: &[f64], cuts: &[Cut]) -> bool {
    sung.iter().any(|&t| {
        cuts.iter()
            .any(|c| c.start + SUNG_INSIDE_CUT_SECS < t && t < c.end - SUNG_INSIDE_CUT_SECS)
    })
}

pub(super) fn find_lyrics(http: &dyn Http, cache: &Path, track: &Track, now: f64) -> FoundLyrics {
    let mut cuts = sponsor::non_music(http, cache, track.names.url, now);
    let music = (!cuts.is_empty()).then(|| music_length(track.length, &cuts));
    let query = text::lyrics_query(&track.names);
    let cached = (!query.title.is_empty()).then(|| lyrics_file(cache, &query, track.length, music));
    let lookup = Lookup {
        http,
        now,
        music,
        cuts: &cuts,
    };
    let lyrics = cached
        .as_deref()
        .and_then(|file| fetch_lyrics(&lookup, track, query, file));
    let played: Vec<PathBuf> = cached
        .into_iter()
        .chain(sponsor::cache_file(cache, track.names.url))
        .collect();
    shelf::played(cache, &played, track.length, now);
    let timed_to_this_video = lyrics
        .as_ref()
        .is_none_or(|l| l.get("synced").is_none() || timed_to_video(l, track.length, &cuts));
    if timed_to_this_video {
        cuts.clear();
    }
    FoundLyrics { lyrics, cuts }
}

#[must_use]
pub(super) fn lyrics_key(title: &str, url: &str, length: f64) -> String {
    format!("{title}\n{url}\n{}", py::round(length))
}

#[must_use]
pub(super) fn load_offset(file: &Path, key: &str) -> Option<f64> {
    let saved: Value = serde_json::from_str(&fs::read_to_string(file).ok()?).ok()?;
    if saved.get("key").and_then(Value::as_str) != Some(key) {
        return None;
    }
    match &saved["offset"] {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => py::float(s),
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        _ => None,
    }
}
