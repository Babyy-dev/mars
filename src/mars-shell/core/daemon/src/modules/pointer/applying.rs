use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use thiserror::Error;
use tokio::process::Command;

use super::choice::PointerSize;
use super::replacing::{self, NotWritten};
use crate::mailbox::CmdError;
use crate::modules::hypr::socket;

const GSETTINGS: &str = "gsettings";
const INTERFACE_SCHEMA: &str = "org.gnome.desktop.interface";
const THEME_KEY: &str = "cursor-theme";
const SIZE_KEY: &str = "cursor-size";
const HYPRLAND_AGREES: &str = "ok";

#[derive(Debug, Error)]
pub(super) enum ApplyError {
    #[error("Hyprland: {0}")]
    Hyprland(io::Error),
    #[error("Hyprland refused the pointer: {0}")]
    Refused(String),
    #[error("{GSETTINGS} {key}: {said}")]
    Gsettings { key: &'static str, said: String },
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error(transparent)]
    NotWritten(#[from] NotWritten),
}

impl From<ApplyError> for CmdError {
    fn from(error: ApplyError) -> CmdError {
        CmdError::new("failed", error.to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Applied {
    pub name: String,
    pub size: PointerSize,
}

impl Applied {
    #[must_use]
    pub(super) fn line(&self) -> String {
        format!("{} {}\n", self.name, self.size.px())
    }

    #[must_use]
    pub(super) fn parsed(line: &str) -> Option<Applied> {
        let (name, size) = line.trim().split_once(' ')?;
        Some(Applied {
            name: name.to_string(),
            size: PointerSize::from_px(size.parse().ok()?)?,
        })
    }

    pub(super) async fn read(state_file: &Path) -> Option<Applied> {
        let line = tokio::fs::read_to_string(state_file).await.ok()?;
        Applied::parsed(&line)
    }
}

pub(super) struct Targets<'places> {
    pub default_theme_file: &'places Path,
    pub state_file: &'places Path,
}

pub(super) async fn shown_by_hyprland(applied: &Applied) -> Result<(), ApplyError> {
    let answer = socket::set_cursor(&applied.name, applied.size.px())
        .await
        .map_err(ApplyError::Hyprland)?;
    if answer == HYPRLAND_AGREES {
        Ok(())
    } else {
        Err(ApplyError::Refused(answer))
    }
}

pub(super) async fn followers_told(applied: &Applied, targets: Targets<'_>) -> Vec<ApplyError> {
    let size = applied.size.px().to_string();
    [
        gsettings_set(THEME_KEY, &applied.name).await,
        gsettings_set(SIZE_KEY, &size).await,
        default_theme_written(targets.default_theme_file, &applied.name).await,
        replacing::replaced(targets.state_file, applied.line().into_bytes())
            .await
            .map_err(ApplyError::from),
    ]
    .into_iter()
    .filter_map(Result::err)
    .collect()
}

pub(super) async fn default_theme_written(file: &Path, name: &str) -> Result<(), ApplyError> {
    let folder = file
        .parent()
        .expect("the default theme file is in a folder");
    let is_link = tokio::fs::symlink_metadata(folder)
        .await
        .is_ok_and(|metadata| metadata.is_symlink());
    if is_link {
        tokio::fs::remove_file(folder)
            .await
            .map_err(|source| ApplyError::Io {
                path: folder.to_path_buf(),
                source,
            })?;
    }
    let inherits = format!("[Icon Theme]\nInherits={name}\n");
    replacing::replaced(file, inherits.into_bytes()).await?;
    Ok(())
}

async fn gsettings_set(key: &'static str, value: &str) -> Result<(), ApplyError> {
    let output = Command::new(GSETTINGS)
        .args(["set", INTERFACE_SCHEMA, key, value])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|source| ApplyError::Io {
            path: PathBuf::from(GSETTINGS),
            source,
        })?;
    if output.status.success() {
        return Ok(());
    }
    Err(ApplyError::Gsettings {
        key,
        said: String::from_utf8_lossy(&output.stderr).trim().to_string(),
    })
}
