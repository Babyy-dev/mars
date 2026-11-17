use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::names::{origin_of_url, picture_name, repo_of_url};
use crate::module::Ctx;
use crate::modules::theme::settings_file::WallpaperSetting;
use crate::modules::theme::theme_dir;
use crate::modules::theme::trial::SettingsFiles;
use crate::util::xdg;

const FILE_ORIGIN: &str = "file:";
const WALLPAPER_LINK: &str = "wallpaper";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Busy {
    Working,
    Idle,
}

#[must_use]
pub(super) fn wallpaper_dir() -> PathBuf {
    xdg::dir("XDG_STATE_HOME", ".local/state").join("mars/wallpaper")
}

#[must_use]
pub(super) fn folded_wallpaper_dir() -> PathBuf {
    xdg::dir("XDG_DATA_HOME", ".local/share").join("mars/wallpaper")
}

fn size_of(file: Option<&Path>) -> u64 {
    file.and_then(|file| fs::metadata(file).ok())
        .map_or(0, |meta| meta.len())
}

fn kept_bytes(setting: &WallpaperSetting) -> u64 {
    let current = size_of(setting.file.as_deref());
    if setting.original == setting.file {
        return current;
    }
    current + size_of(setting.original.as_deref())
}

fn name_of(origin: &str) -> String {
    picture_name(origin.strip_prefix(FILE_ORIGIN).unwrap_or(origin))
}

fn linked_wallpaper() -> Option<PathBuf> {
    let link = theme_dir().join(WALLPAPER_LINK);
    let target = fs::read_link(&link).ok()?;
    Some(link.parent()?.join(target))
}

fn state_of(setting: &WallpaperSetting, busy: Busy) -> Value {
    json!({
        "file": setting.file.clone().or_else(linked_wallpaper),
        "origin": setting.origin,
        "name": setting.origin.as_deref().map(name_of),
        "recolour": setting.recolour,
        "follow": setting.follow,
        "strength": setting.strength,
        "favourites": favourites_of(setting),
        "busy": busy == Busy::Working,
        "bytes": kept_bytes(setting),
    })
}

fn favourites_of(setting: &WallpaperSetting) -> Value {
    let schemes: serde_json::Map<String, Value> = setting
        .favourites
        .iter()
        .map(|(scheme, urls)| {
            let pictures: Vec<Value> = urls
                .iter()
                .map(|url| {
                    json!({
                        "url": url,
                        "name": picture_name(&origin_of_url(url)),
                        "repo": repo_of_url(url),
                    })
                })
                .collect();
            (scheme.clone(), json!(pictures))
        })
        .collect();
    Value::Object(schemes)
}

pub(super) async fn publish(ctx: &Ctx, busy: Busy) {
    let files = SettingsFiles::of(&ctx.opts.dir);
    let read = tokio::task::spawn_blocking(move || {
        let settings = files.in_effect_or_default();
        state_of(&settings.wallpaper, busy)
    })
    .await;
    match read {
        Ok(state) => ctx.state("wallpaper", state),
        Err(error) => log::warn!("reading the wallpaper's settings: {error}"),
    }
}

#[must_use]
pub(super) fn file_origin(path: &Path) -> String {
    format!("{FILE_ORIGIN}{}", path.display())
}

pub(super) fn swept(folder: &Path, files: &SettingsFiles) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if !path.is_file() || files.uses(&path) {
            continue;
        }
        match fs::remove_file(&path) {
            Ok(()) => log::info!("removed the unused {}", path.display()),
            Err(error) => log::warn!("{}: {error}", path.display()),
        }
    }
}
