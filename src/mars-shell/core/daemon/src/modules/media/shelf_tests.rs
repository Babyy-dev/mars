use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, process};

use super::shelf::{self, Plays, Shelf};

fn shelf_of(entries: impl IntoIterator<Item = (String, f64, u32)>) -> Shelf {
    entries
        .into_iter()
        .map(|(name, last, count)| (name, Plays { last, count }))
        .collect()
}

fn once_each(names: &str, count: usize, newest: f64) -> Vec<(String, f64, u32)> {
    (0..count)
        .map(|n| (format!("{names}/{n}"), newest - n as f64, 1))
        .collect()
}

#[test]
fn songs_played_again_outlast_a_run_of_new_ones() {
    let favourites = (0..10).map(|n| (format!("favourite/{n}"), 0.0, 5));
    let new_ones = once_each("new", 1000, 10_000.0);
    let kept = shelf::kept(&shelf_of(favourites.chain(new_ones)));
    assert!((0..10).all(|n| kept.contains(&format!("favourite/{n}"))));
    assert!(kept.contains("new/0") && kept.contains("new/199"));
    assert!(!kept.contains("new/200"), "the recent tier holds 200");
}

#[test]
fn the_frequent_tier_does_not_eat_the_recent_one() {
    let frequent = (0..400).map(|n| (format!("frequent/{n}"), 0.0, 2 + n));
    let recent = once_each("recent", 300, 10_000.0);
    let kept = shelf::kept(&shelf_of(frequent.chain(recent)));
    assert_eq!(kept.len(), 500);
    assert!(kept.contains("frequent/399") && !kept.contains("frequent/99"));
    assert!(kept.contains("recent/199") && !kept.contains("recent/200"));
}

#[test]
fn a_frequent_song_falls_back_to_the_recent_tier() {
    let frequent = (0..300).map(|n| (format!("frequent/{n}"), 0.0, 10));
    let pushed_out = [("pushed_out".to_string(), 5_000.0, 2)];
    let kept = shelf::kept(&shelf_of(frequent.chain(pushed_out)));
    assert!(kept.contains("pushed_out"));
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_dir_all(&self.0) {
            log::debug!("removing {}: {e}", self.0.display());
        }
    }
}

fn cache_with(files: &[&str]) -> Scratch {
    let dir = env::temp_dir().join(format!("mars-core-media-shelf-{}", process::id()));
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    for file in files {
        let file = dir.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "{}").unwrap();
    }
    Scratch(dir)
}

fn plays_of(cache: &Path) -> Shelf {
    serde_json::from_str(&fs::read_to_string(cache.join("plays.json")).unwrap()).unwrap()
}

#[test]
fn a_play_counts_once_per_listen() {
    let cache = cache_with(&["lyrics/song.json", "nonmusic/video.json"]);
    let files = [
        cache.0.join("lyrics/song.json"),
        cache.0.join("nonmusic/video.json"),
    ];
    let length = 200.0;
    let first = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs_f64();
    shelf::played(&cache.0, &files, length, first);
    shelf::played(&cache.0, &files, length, first + 30.0);
    shelf::played(&cache.0, &files, length, first + 300.0);
    let plays = plays_of(&cache.0);
    assert_eq!(plays["lyrics/song.json"].count, 2);
    assert!(plays["nonmusic/video.json"].last > first + 299.0);
}
