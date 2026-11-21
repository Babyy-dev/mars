use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

const RECENT_KEEP: usize = 200;
const FREQUENT_KEEP: usize = 300;
const FREQUENT_FROM_PLAYS: u32 = 2;
const SAME_PLAY_MIN_SECS: f64 = 60.0;
const PLAYS_FILE: &str = "plays.json";
const FOLDERS: [&str; 2] = ["lyrics", "nonmusic"];

static KEEPING: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub(super) struct Plays {
    pub last: f64,
    pub count: u32,
}

pub(super) type Shelf = HashMap<String, Plays>;

pub(super) fn played(cache: &Path, files: &[PathBuf], length: f64, now: f64) {
    let _keeping = KEEPING.lock().unwrap_or_else(PoisonError::into_inner);
    let plays_file = cache.join(PLAYS_FILE);
    let mut shelf = on_disk(cache, &saved(&plays_file));
    let again_after = length.max(SAME_PLAY_MIN_SECS);
    for name in files.iter().filter_map(|file| name_in(cache, file)) {
        if let Some(plays) = shelf.get_mut(&name) {
            if now - plays.last >= again_after {
                plays.count += 1;
            }
            plays.last = now;
        }
    }
    let keep = kept(&shelf);
    shelf.retain(|name, _| {
        let kept = keep.contains(name);
        if !kept && let Err(e) = fs::remove_file(cache.join(name)) {
            log::debug!("media: dropping {name} from the cache: {e}");
        }
        kept
    });
    save(&plays_file, &shelf);
}

#[must_use]
pub(super) fn kept(shelf: &Shelf) -> HashSet<String> {
    let mut by_plays: Vec<(&String, &Plays)> = shelf
        .iter()
        .filter(|(_, plays)| plays.count >= FREQUENT_FROM_PLAYS)
        .collect();
    by_plays.sort_by(|(_, a), (_, b)| b.count.cmp(&a.count).then(b.last.total_cmp(&a.last)));
    let mut keep: HashSet<&String> = by_plays
        .into_iter()
        .take(FREQUENT_KEEP)
        .map(|(name, _)| name)
        .collect();
    let mut by_last: Vec<(&String, &Plays)> = shelf
        .iter()
        .filter(|(name, _)| !keep.contains(name))
        .collect();
    by_last.sort_by(|(_, a), (_, b)| b.last.total_cmp(&a.last));
    keep.extend(by_last.into_iter().take(RECENT_KEEP).map(|(name, _)| name));
    keep.into_iter().cloned().collect()
}

fn name_in(cache: &Path, file: &Path) -> Option<String> {
    Some(file.strip_prefix(cache).ok()?.to_str()?.to_string())
}

fn saved(plays_file: &Path) -> Shelf {
    fs::read_to_string(plays_file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn on_disk(cache: &Path, saved: &Shelf) -> Shelf {
    let mut shelf = Shelf::new();
    for folder in FOLDERS {
        let Ok(entries) = fs::read_dir(cache.join(folder)) else {
            continue;
        };
        for entry in entries.flatten() {
            let file = entry.path();
            if file.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let Some(name) = name_in(cache, &file) else {
                continue;
            };
            let plays = saved.get(&name).copied().or_else(|| first_play(&entry));
            if let Some(plays) = plays {
                shelf.insert(name, plays);
            }
        }
    }
    shelf
}

fn first_play(entry: &fs::DirEntry) -> Option<Plays> {
    let written = entry.metadata().ok()?.modified().ok()?;
    Some(Plays {
        last: written.duration_since(UNIX_EPOCH).ok()?.as_secs_f64(),
        count: 1,
    })
}

fn save(plays_file: &Path, shelf: &Shelf) {
    let partial = plays_file.with_extension("json.part");
    let written = serde_json::to_string(shelf)
        .map_err(std::io::Error::other)
        .and_then(|text| fs::write(&partial, text))
        .and_then(|()| fs::rename(&partial, plays_file));
    if let Err(e) = written {
        log::warn!("media: keeping {}: {e}", plays_file.display());
    }
}
