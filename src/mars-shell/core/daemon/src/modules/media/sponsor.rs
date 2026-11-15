use std::cmp::Reverse;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::lyrics::LOOKUPS_KEEP;
use super::text::youtube_id;
use crate::util::http::{Http, HttpErr, Quoting, hex, quote};

const SPONSORBLOCK: &str = "https://sponsor.ajay.app/api/skipSegments/";
const NON_MUSIC_TTL_SECS: f64 = 6.0 * 3600.0;
const HASH_PREFIX_LEN: usize = 4;
const NON_MUSIC: &str = "music_offtopic";
const FALLBACK_CUTS: [&str; 4] = ["intro", "outro", "selfpromo", "sponsor"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Cut {
    pub start: f64,
    pub end: f64,
}

impl Cut {
    fn from_pair(pair: &Value) -> Cut {
        Cut {
            start: pair.get(0).and_then(Value::as_f64).unwrap_or(0.0),
            end: pair.get(1).and_then(Value::as_f64).unwrap_or(0.0),
        }
    }
}

fn read_cached(file: &Path, now: f64) -> Option<Vec<Cut>> {
    let hit: Value = serde_json::from_str(&fs::read_to_string(file).ok()?).ok()?;
    let at = hit.get("at").and_then(Value::as_f64)?;
    let segments = hit.get("segments").and_then(Value::as_array)?;
    (now - at < NON_MUSIC_TTL_SECS).then(|| segments.iter().map(Cut::from_pair).collect())
}

fn write_cache(dir: &Path, file: &Path, cuts: &[Cut], now: f64) {
    let segments: Vec<Value> = cuts.iter().map(|c| json!([c.start, c.end])).collect();
    let written = fs::create_dir_all(dir)
        .and_then(|()| fs::write(file, json!({"at": now, "segments": segments}).to_string()));
    if let Err(e) = written {
        log::warn!("media: caching SponsorBlock in {}: {e}", file.display());
    }
}

fn query_url(video: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(video.as_bytes());
    let digest = hex(&hasher.finalize());
    let prefix = &digest[..HASH_PREFIX_LEN];
    let categories: Vec<String> = [NON_MUSIC]
        .into_iter()
        .chain(FALLBACK_CUTS)
        .map(|c| format!("\"{c}\""))
        .collect();
    let list = format!("[{}]", categories.join(", "));
    format!(
        "{SPONSORBLOCK}{prefix}?categories={}",
        quote(&list, Quoting::Form)
    )
}

fn segments_of<'a>(videos: &'a [Value], video: &str) -> Vec<&'a Value> {
    videos
        .iter()
        .filter(|v| v.get("videoID").and_then(Value::as_str) == Some(video))
        .filter_map(|v| v.get("segments").and_then(Value::as_array))
        .flatten()
        .collect()
}

fn category(segment: &Value) -> &str {
    segment
        .get("category")
        .and_then(Value::as_str)
        .unwrap_or("")
}

fn merged_cuts(segments: &[&Value]) -> Vec<Cut> {
    let mut picked: Vec<&Value> = segments
        .iter()
        .copied()
        .filter(|s| category(s) == NON_MUSIC)
        .collect();
    if picked.is_empty() {
        picked = segments
            .iter()
            .copied()
            .filter(|s| FALLBACK_CUTS.contains(&category(s)))
            .collect();
    }
    let mut spans: Vec<Cut> = picked
        .iter()
        .filter_map(|s| {
            s.get("segment")
                .filter(|v| v.is_array())
                .map(Cut::from_pair)
        })
        .collect();
    spans.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.end.total_cmp(&b.end)));
    let mut merged: Vec<Cut> = Vec::new();
    for span in spans {
        match merged.last_mut() {
            Some(last) if span.start <= last.end => last.end = last.end.max(span.end),
            _ => merged.push(span),
        }
    }
    merged
}

pub(super) fn non_music(http: &dyn Http, cache: &Path, url: &str, now: f64) -> Vec<Cut> {
    let video = youtube_id(url);
    if video.is_empty() {
        return Vec::new();
    }
    let dir = cache.join("nonmusic");
    let cached = dir.join(format!("{video}.json"));
    if let Some(cuts) = read_cached(&cached, now) {
        return cuts;
    }
    let videos: Vec<Value> = match http.get(&query_url(&video)) {
        Ok(body) => {
            let Ok(Value::Array(videos)) = serde_json::from_slice::<Value>(&body) else {
                log::info!("SponsorBlock: an answer of another shape");
                return Vec::new();
            };
            videos
        }
        Err(HttpErr::Status(404)) => Vec::new(),
        Err(e) => {
            log::info!("SponsorBlock: {e:?}");
            return Vec::new();
        }
    };
    let cuts = merged_cuts(&segments_of(&videos, &video));
    write_cache(&dir, &cached, &cuts, now);
    prune(&dir, LOOKUPS_KEEP);
    cuts
}

#[must_use]
pub(super) fn music_length(length: f64, cuts: &[Cut]) -> f64 {
    let cut: f64 = cuts
        .iter()
        .filter(|c| c.start < length)
        .map(|c| c.end.min(length) - c.start)
        .sum();
    length - cut
}

#[must_use]
pub(super) fn to_song(t: f64, cuts: &[Cut]) -> f64 {
    let mut cut = 0.0;
    for c in cuts {
        if t <= c.start {
            break;
        }
        cut += t.min(c.end) - c.start;
    }
    t - cut
}

#[must_use]
pub(super) fn to_video(t: f64, cuts: &[Cut]) -> f64 {
    let mut t = t;
    for c in cuts {
        if t >= c.start {
            t += c.end - c.start;
        }
    }
    t
}

pub(super) fn prune(folder: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let mut files: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.sort_by_key(|(modified, _)| Reverse(*modified));
    for (_, old) in files.into_iter().skip(keep) {
        if let Err(e) = fs::remove_file(&old) {
            log::debug!("media: pruning {}: {e}", old.display());
        }
    }
}
