use std::path::{Path, PathBuf};

use super::depth_files::DepthFiles;
use super::recolouring::{self, Recipe};
use super::setting::{current_setting, removed, text_entry};
use super::state::wallpaper_dir;
use crate::mailbox::CmdError;
use crate::modules::theme::settings_file::{Entry, Update};
use crate::modules::theme::trial::SettingsFiles;
use crate::util::now_ms;

const WALLPAPER_TABLE: &str = "wallpaper";

pub(in crate::modules) async fn recoloured_to_scheme(
    source: Option<&Path>,
    files: &SettingsFiles,
) -> Result<Option<PathBuf>, CmdError> {
    let before = current_setting(files).await?;
    let Some(original) = before.original.clone().filter(|_| before.recolour) else {
        return Ok(None);
    };
    let made_before = before.made_for.as_deref().and_then(Recipe::from_made_for);
    let palette = if before.follow {
        recolouring::palette(source, files).await?
    } else if let Some(made) = &made_before {
        made.palette.clone()
    } else {
        return Ok(None);
    };
    let recipe = Recipe {
        palette,
        strength: before.strength,
    };
    if made_before.as_ref() == Some(&recipe) {
        return Ok(None);
    }
    let into = wallpaper_dir().join(format!("{}.jpg", now_ms()));
    let file = recolouring::recoloured(&original, into, &recipe).await?;
    let entries = vec![
        ("file", text_entry(&file)),
        ("made_for", Entry::Text(recipe.made_for())),
    ];
    let kept_original = original.clone();
    let in_effect = files.clone();
    let written = tokio::task::spawn_blocking(move || {
        in_effect.written_in_effect_if(WALLPAPER_TABLE, &entries, |now| {
            now.wallpaper.original.as_ref() == Some(&kept_original)
        })
    })
    .await
    .map_err(|error| CmdError::new("internal", error.to_string()))?
    .map_err(|error| CmdError::new("failed", error.to_string()))?;
    match written {
        Update::Written(_) => Ok(before.file),
        Update::Unchanged(_) => {
            removed(&file).await;
            Ok(None)
        }
    }
}

pub(in crate::modules) async fn removed_if_unused(files: &SettingsFiles, file: &Path) {
    let folder = wallpaper_dir();
    if file.parent() != Some(folder.as_path()) {
        return;
    }
    let files = files.clone();
    let checked = file.to_path_buf();
    let in_use = tokio::task::spawn_blocking(move || files.uses(&checked)).await;
    if !matches!(in_use, Ok(false)) {
        return;
    }
    removed(file).await;
    if let Some(depth) = DepthFiles::of(file, &folder) {
        depth.removed().await;
    }
}
