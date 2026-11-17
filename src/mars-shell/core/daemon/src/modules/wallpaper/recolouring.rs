use std::path::{Path, PathBuf};
use std::process::Stdio;

use tokio::process::Command;

use crate::mailbox::CmdError;
use crate::modules::theme::schemes;
use crate::modules::theme::settings_file::ThemeChoice;
use crate::modules::theme::trial::SettingsFiles;

const PROGRAM: &str = "mars-recolour";

pub(super) async fn palette(
    source: Option<&Path>,
    files: &SettingsFiles,
) -> Result<Vec<String>, CmdError> {
    let files = files.clone();
    let source = source
        .ok_or_else(|| CmdError::unavailable("the theme folder isn't there".into()))?
        .to_path_buf();
    tokio::task::spawn_blocking(move || {
        let settings = files
            .read_in_effect()
            .map_err(|error| CmdError::new("failed", error.to_string()))?;
        let choice: ThemeChoice = settings.theme;
        schemes::palette_of(&source, &choice)
            .map_err(|error| CmdError::new("failed", error.to_string()))
    })
    .await
    .map_err(|error| CmdError::new("internal", error.to_string()))?
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Recipe {
    pub palette: Vec<String>,
    pub strength: f64,
}

impl Recipe {
    #[must_use]
    pub(super) fn made_for(&self) -> String {
        format!("{}@{}", self.palette.join(","), self.strength)
    }

    #[must_use]
    pub(super) fn from_made_for(made_for: &str) -> Option<Recipe> {
        let (palette, strength) = made_for.rsplit_once('@')?;
        Some(Recipe {
            palette: palette.split(',').map(String::from).collect(),
            strength: strength.parse().ok()?,
        })
    }
}

pub(super) async fn recoloured(
    original: &Path,
    into: PathBuf,
    recipe: &Recipe,
) -> Result<PathBuf, CmdError> {
    let palette = recipe.palette.join(",");
    let strength = recipe.strength.to_string();
    let asked = [
        "--palette",
        palette.as_str(),
        "--strength",
        strength.as_str(),
    ];
    ran(original, into, &asked, "Couldn't recolour the picture").await
}

pub(super) async fn shrunk(
    picture: &Path,
    into: PathBuf,
    cover: &str,
) -> Result<PathBuf, CmdError> {
    ran(
        picture,
        into,
        &["--cover", cover],
        "Couldn't read the picture",
    )
    .await
}

async fn ran(
    input: &Path,
    into: PathBuf,
    asked: &[&str],
    failure: &str,
) -> Result<PathBuf, CmdError> {
    let output = Command::new(PROGRAM)
        .arg(input)
        .arg(&into)
        .args(asked)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|error| CmdError::new("failed", format!("{PROGRAM}: {error}")))?;
    if output.status.success() {
        return Ok(into);
    }
    let said = String::from_utf8_lossy(&output.stderr);
    log::warn!("{PROGRAM} {}: {}", input.display(), said.trim());
    if let Err(error) = tokio::fs::remove_file(&into).await {
        log::debug!("{}: {error}", into.display());
    }
    Err(CmdError::new("failed", failure.to_string()))
}
