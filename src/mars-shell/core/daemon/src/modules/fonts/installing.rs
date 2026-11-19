use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tokio::task::JoinSet;

use super::catalog::{PICKED_FILE_ID, RemoteFile};
use super::font_kind::FontKind;
use super::fontconfig;
use super::install_error::InstallError;
use crate::modules::theme::settings_file::{Entry, FONT_FAMILY, FONT_ID, FontChoice};
use crate::modules::theme::trial::{Mode, SettingsFiles};
use crate::util::download::{self, DownloadError};
use crate::util::xdg;

const INCOMING: &str = "incoming";
const MAX_FONT_BYTES: u64 = 16 * 1024 * 1024;

#[must_use]
pub(super) fn fonts_folder() -> PathBuf {
    xdg::dir("XDG_DATA_HOME", ".local/share").join("fonts/mars")
}

#[must_use]
pub(super) fn kind_folder(fonts_folder: &Path, kind: FontKind) -> PathBuf {
    fonts_folder.join(kind.as_str())
}

pub(super) enum Wanted {
    Default,
    Listed {
        choice: FontChoice,
        files: Vec<RemoteFile>,
    },
    Picked(PathBuf),
}

pub(super) struct Job {
    pub folder: PathBuf,
    pub kind: FontKind,
    pub settings: SettingsFiles,
    pub wanted: Wanted,
}

#[derive(Debug)]
pub(super) struct Installed {
    pub choice: Option<FontChoice>,
    pub upright: Option<PathBuf>,
}

struct Staged {
    incoming: PathBuf,
    name: String,
}

impl Staged {
    fn named(folder: &Path, name: &str) -> Staged {
        Staged {
            incoming: folder.join(format!(".{name}.{INCOMING}")),
            name: name.to_string(),
        }
    }
}

pub(super) async fn installed(job: Job) -> Result<Installed, InstallError> {
    tokio::fs::create_dir_all(&job.folder)
        .await
        .map_err(InstallError::io(&job.folder))?;
    let (choice, staged) = match job.wanted {
        Wanted::Default => (None, Vec::new()),
        Wanted::Listed { choice, files } => {
            let staged: Vec<Staged> = files
                .iter()
                .map(|file| Staged::named(&job.folder, &file.name))
                .collect();
            if let Err(error) = all_fetched(&choice.family, files, &staged).await {
                removed_all(&staged).await;
                return Err(error);
            }
            (Some(choice), staged)
        }
        Wanted::Picked(source) => {
            let (family, staged) = copied_in(&job.folder, &source).await?;
            let choice = FontChoice {
                id: PICKED_FILE_ID.to_string(),
                family,
            };
            (Some(choice), vec![staged])
        }
    };
    if let Err(error) = settings_written(job.settings, job.kind, choice.clone()).await {
        removed_all(&staged).await;
        return Err(error);
    }
    let folder = job.folder;
    let upright = tokio::task::spawn_blocking(move || placed(&folder, &staged)).await??;
    Ok(Installed { choice, upright })
}

async fn all_fetched(
    family: &str,
    files: Vec<RemoteFile>,
    staged: &[Staged],
) -> Result<(), InstallError> {
    let mut fetching = JoinSet::new();
    for (file, staged) in files.into_iter().zip(staged) {
        let into = staged.incoming.clone();
        let family = family.to_string();
        fetching.spawn(async move { fetched(file, &into, family).await });
    }
    while let Some(done) = fetching.join_next().await {
        let done = done.map_err(InstallError::from).and_then(|fetched| fetched);
        if done.is_err() {
            fetching.shutdown().await;
            return done;
        }
    }
    Ok(())
}

async fn fetched(file: RemoteFile, into: &Path, family: String) -> Result<(), InstallError> {
    download::downloaded(&file.url, into, MAX_FONT_BYTES)
        .await
        .map_err(|error| match error {
            DownloadError::Offline => InstallError::Offline,
            DownloadError::NotStarted(_) | DownloadError::TooLarge(_) | DownloadError::Failed => {
                InstallError::Download(family.clone())
            }
        })?;
    match fontconfig::font_family(into).await {
        Some(_) => Ok(()),
        None => Err(InstallError::NotFont(format!("{family}: {}", file.name))),
    }
}

async fn copied_in(folder: &Path, source: &Path) -> Result<(String, Staged), InstallError> {
    let name = source
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or_else(|| InstallError::NotFont(source.display().to_string()))?;
    let staged = Staged::named(folder, &name);
    if let Err(error) = tokio::fs::copy(source, &staged.incoming).await {
        removed_all(std::slice::from_ref(&staged)).await;
        return Err(InstallError::io(source)(error));
    }
    let Some(family) = fontconfig::font_family(&staged.incoming).await else {
        removed_all(std::slice::from_ref(&staged)).await;
        return Err(InstallError::NotFont(name));
    };
    Ok((family, staged))
}

async fn settings_written(
    settings: SettingsFiles,
    kind: FontKind,
    choice: Option<FontChoice>,
) -> Result<(), InstallError> {
    let entries = match choice {
        Some(choice) => [
            (FONT_ID, Entry::Text(choice.id)),
            (FONT_FAMILY, Entry::Text(choice.family)),
        ],
        None => [(FONT_ID, Entry::Absent), (FONT_FAMILY, Entry::Absent)],
    };
    tokio::task::spawn_blocking(move || {
        settings.written(Mode::Save, kind.settings_table(), &entries)
    })
    .await??;
    Ok(())
}

async fn removed_all(staged: &[Staged]) {
    for file in staged {
        match tokio::fs::remove_file(&file.incoming).await {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => log::warn!("{}: {error}", file.incoming.display()),
        }
    }
}

fn placed(folder: &Path, staged: &[Staged]) -> Result<Option<PathBuf>, InstallError> {
    for file in staged {
        let into = folder.join(&file.name);
        fs::rename(&file.incoming, &into).map_err(InstallError::io(&into))?;
    }
    let kept: BTreeSet<&str> = staged.iter().map(|file| file.name.as_str()).collect();
    let entries = fs::read_dir(folder).map_err(InstallError::io(folder))?;
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name();
        if name.to_str().is_some_and(|name| kept.contains(name)) {
            continue;
        }
        let path = entry.path();
        if let Err(error) = fs::remove_file(&path) {
            log::warn!("{}: {error}", path.display());
        }
    }
    Ok(staged.first().map(|upright| folder.join(&upright.name)))
}

#[must_use]
pub(super) fn placed_upright(
    folder: &Path,
    choice: &FontChoice,
    catalog_upright: Option<&str>,
) -> Option<PathBuf> {
    if choice.id == PICKED_FILE_ID {
        let entries = fs::read_dir(folder).ok()?;
        return entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| !name.starts_with('.'))
            });
    }
    let upright = folder.join(catalog_upright?);
    upright.exists().then_some(upright)
}
