use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::state::{folded_wallpaper_dir, wallpaper_dir};
use crate::modules::theme::settings_file::{self, Edit, Entry, Settings, WhenMissing};
use crate::modules::theme::trial::SettingsFiles;

const WALLPAPER_TABLE: &str = "wallpaper";
const PATH_KEYS: [&str; 2] = ["file", "original"];

fn moved_file(old: &Path, from: &Path, to: &Path) -> io::Result<Option<PathBuf>> {
    if old.parent() != Some(from) {
        return Ok(None);
    }
    let Some(name) = old.file_name() else {
        return Ok(None);
    };
    let new = to.join(name);
    if old.exists() {
        fs::rename(old, &new)?;
    }
    Ok(Some(new))
}

fn moved_in(settings_path: &Path, from: &Path, to: &Path) -> io::Result<bool> {
    let Ok(settings) = settings_file::read_settings(settings_path) else {
        return Ok(false);
    };
    let Settings { wallpaper, .. } = settings;
    let mut entries = Vec::new();
    for (key, old) in PATH_KEYS
        .into_iter()
        .zip([wallpaper.file, wallpaper.original])
    {
        let Some(old) = old else { continue };
        if let Some(new) = moved_file(&old, from, to)? {
            entries.push((key, Entry::Text(new.display().to_string())));
        }
    }
    if entries.is_empty() {
        return Ok(false);
    }
    let edit = Edit {
        path: settings_path,
        when_missing: WhenMissing::Leave,
        table_name: WALLPAPER_TABLE,
        entries: &entries,
    };
    settings_file::edited(&edit, |_| true).map_err(io::Error::other)?;
    Ok(true)
}

fn moved(files: &SettingsFiles) -> io::Result<bool> {
    let from = folded_wallpaper_dir();
    if !from.is_dir() {
        return Ok(false);
    }
    let to = wallpaper_dir();
    fs::create_dir_all(&to)?;
    let saved = moved_in(&files.saved, &from, &to)?;
    let tried = files.trying() && moved_in(&files.trial, &from, &to)?;
    fs::remove_dir_all(&from)?;
    log::info!(
        "wallpapers moved from {} to {}",
        from.display(),
        to.display()
    );
    Ok(saved || tried)
}

pub(super) async fn moved_out_of_the_repo(files: &SettingsFiles) -> bool {
    let files = files.clone();
    match tokio::task::spawn_blocking(move || moved(&files)).await {
        Ok(Ok(relinked)) => relinked,
        Ok(Err(error)) => {
            log::warn!(
                "moving the wallpapers out of {}: {error}",
                folded_wallpaper_dir().display()
            );
            false
        }
        Err(error) => {
            log::warn!("moving the wallpapers: {error}");
            false
        }
    }
}
