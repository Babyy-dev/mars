use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tokio::io::AsyncReadExt;

use super::catalog;
use super::download::{self, MAX_PICTURE_BYTES};
use super::following;
use super::names::{is_inside, origin_of_url};
use super::recolouring::{self, Recipe};
use super::state::{self, file_origin, wallpaper_dir};
use crate::mailbox::CmdError;
use crate::module::Ctx;
use crate::modules::theme::schemes;
use crate::modules::theme::settings_file::{self, Entry, SettingsError, WallpaperSetting};
use crate::modules::theme::trial::{Mode, SettingsFiles};
use crate::util::now_ms;

const WALLPAPER_TABLE: &str = "wallpaper";
const FAVOURITES_TABLE: &str = "wallpaper.favourites";
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG_SIGNATURE: &[u8] = b"\xff\xd8\xff";
const SIGNATURE_BYTES: u64 = 8;
const WEB: &str = "https://";

enum Source {
    Web(String),
    Local(PathBuf),
}

pub(super) struct Request {
    source: Source,
    recolour: bool,
    strength: Option<f64>,
}

pub(super) fn strength_of(value: Option<&Value>) -> Result<Option<f64>, CmdError> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_f64()
            .filter(|strength| (0.0..=1.0).contains(strength))
            .map(Some)
            .ok_or_else(|| CmdError::bad_request("strength: a number from 0 to 1".into())),
    }
}

impl Request {
    pub(super) fn from_args(args: &Value) -> Result<Request, CmdError> {
        let text = |key: &str| args.get(key).and_then(Value::as_str);
        let source = match (text("url"), text("path")) {
            (Some(url), None) if url.starts_with(WEB) => Source::Web(url.to_string()),
            (None, Some(path)) if Path::new(path).is_absolute() => {
                Source::Local(PathBuf::from(path))
            }
            _ => {
                return Err(CmdError::bad_request(
                    "url (https) or path (absolute): one of them".into(),
                ));
            }
        };
        let recolour = match args.get("recolour") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(recolour)) => *recolour,
            Some(_) => return Err(CmdError::bad_request("recolour: true or false".into())),
        };
        Ok(Request {
            source,
            recolour,
            strength: strength_of(args.get("strength"))?,
        })
    }

    fn origin(&self) -> String {
        match &self.source {
            Source::Web(url) => origin_of_url(url),
            Source::Local(path) => file_origin(path),
        }
    }
}

fn not_a_picture() -> CmdError {
    CmdError::new("failed", "Not a JPEG or PNG picture".into())
}

async fn picture_extension(file: &Path) -> Result<&'static str, CmdError> {
    let mut start = Vec::new();
    let opened = tokio::fs::File::open(file)
        .await
        .map_err(|error| CmdError::new("failed", error.to_string()))?;
    if opened
        .metadata()
        .await
        .is_ok_and(|meta| meta.len() > MAX_PICTURE_BYTES)
    {
        return Err(CmdError::new("failed", "The picture is over 40 MB".into()));
    }
    opened
        .take(SIGNATURE_BYTES)
        .read_to_end(&mut start)
        .await
        .map_err(|error| CmdError::new("failed", error.to_string()))?;
    if start.starts_with(PNG_SIGNATURE) {
        Ok("png")
    } else if start.starts_with(JPEG_SIGNATURE) {
        Ok("jpg")
    } else {
        Err(not_a_picture())
    }
}

pub(super) async fn removed(file: &Path) {
    if let Err(error) = tokio::fs::remove_file(file).await {
        log::debug!("{}: {error}", file.display());
    }
}

async fn fetched_original(source: &Source, folder: &Path, stamp: i64) -> Result<PathBuf, CmdError> {
    let part = folder.join(format!("{stamp}.part"));
    let got = match source {
        Source::Web(url) => download::downloaded(url, &part).await,
        Source::Local(path) => tokio::fs::copy(path, &part)
            .await
            .map(drop)
            .map_err(|error| CmdError::new("failed", format!("{}: {error}", path.display()))),
    };
    let checked = match got {
        Ok(()) => picture_extension(&part).await,
        Err(error) => Err(error),
    };
    let extension = match checked {
        Ok(extension) => extension,
        Err(error) => {
            removed(&part).await;
            return Err(error);
        }
    };
    let original = folder.join(format!("{stamp}-original.{extension}"));
    tokio::fs::rename(&part, &original)
        .await
        .map_err(|error| CmdError::new("failed", error.to_string()))?;
    Ok(original)
}

fn blocking_failed(error: &tokio::task::JoinError) -> CmdError {
    CmdError::new("internal", error.to_string())
}

fn settings_failed(error: &SettingsError) -> CmdError {
    CmdError::new("failed", error.to_string())
}

async fn written(
    files: &SettingsFiles,
    mode: Mode,
    table_name: &'static str,
    entries: Vec<(&'static str, Entry)>,
) -> Result<WallpaperSetting, CmdError> {
    let files = files.clone();
    tokio::task::spawn_blocking(move || files.written(mode, table_name, &entries))
        .await
        .map_err(|error| blocking_failed(&error))?
        .map(|settings| settings.wallpaper)
        .map_err(|error| settings_failed(&error))
}

pub(super) async fn current_setting(files: &SettingsFiles) -> Result<WallpaperSetting, CmdError> {
    let files = files.clone();
    tokio::task::spawn_blocking(move || files.read_in_effect())
        .await
        .map_err(|error| blocking_failed(&error))?
        .map(|settings| settings.wallpaper)
        .map_err(|error| settings_failed(&error))
}

pub(super) fn saved_original(files: &SettingsFiles) -> Result<Option<PathBuf>, SettingsError> {
    settings_file::read_settings(&files.saved).map(|settings| settings.wallpaper.original)
}

pub(super) fn text_entry(path: &Path) -> Entry {
    Entry::Text(path.display().to_string())
}

pub(super) struct Change<'change> {
    pub ctx: &'change Ctx,
    pub source: Option<&'change Path>,
    pub files: &'change SettingsFiles,
    pub mode: Mode,
}

async fn made_file(
    original: &Path,
    into: PathBuf,
    recipe: Option<&Recipe>,
) -> Result<PathBuf, CmdError> {
    let Some(recipe) = recipe else {
        return Ok(original.to_path_buf());
    };
    let made = recolouring::recoloured(original, into, recipe).await;
    if made.is_err() {
        removed(original).await;
    }
    made
}

pub(super) enum Picked {
    Changed { replaced: Vec<PathBuf> },
    Kept,
}

impl Change<'_> {
    pub(super) async fn picture_set(&self, request: Request) -> Result<(), CmdError> {
        let replaced = self.picture_placed(request).await?;
        let applied = self.ctx.hub.ask("theme.apply", json!({})).await;
        applied.map_err(|_| CmdError::unavailable("the theme is restarting".into()))??;
        for old in replaced {
            following::removed_if_unused(self.files, &old).await;
        }
        Ok(())
    }

    pub(super) async fn picked_for_scheme(&self, scheme: &str) -> Result<Picked, CmdError> {
        let source = self
            .source
            .ok_or_else(|| CmdError::unavailable("the theme folder isn't there".into()))?
            .to_path_buf();
        let current = current_setting(self.files).await?;
        let id = scheme.to_string();
        let collections =
            tokio::task::spawn_blocking(move || schemes::collections_of(&source, &id))
                .await
                .map_err(|error| blocking_failed(&error))?
                .map_err(|error| CmdError::not_found(error.to_string()))?;
        let favourite = current.favourites.get(scheme).and_then(|urls| urls.first());
        let (url, made_for_scheme) = if let Some(favourite) = favourite {
            let origin = origin_of_url(favourite);
            let made = collections
                .iter()
                .any(|collection| is_inside(&origin, collection));
            (favourite.clone(), made)
        } else if let Some(collection) = collections.first() {
            match catalog::first_picture(collection.clone()).await? {
                Some(url) => (url, true),
                None => return Ok(Picked::Kept),
            }
        } else {
            return Ok(Picked::Kept);
        };
        if current.origin.as_deref() == Some(origin_of_url(&url).as_str()) {
            return Ok(Picked::Kept);
        }
        let request = Request {
            source: Source::Web(url),
            recolour: !made_for_scheme,
            strength: None,
        };
        let replaced = self.picture_placed(request).await?;
        Ok(Picked::Changed { replaced })
    }

    async fn picture_placed(&self, request: Request) -> Result<Vec<PathBuf>, CmdError> {
        let folder = wallpaper_dir();
        tokio::fs::create_dir_all(&folder)
            .await
            .map_err(|error| CmdError::new("failed", format!("{}: {error}", folder.display())))?;
        let stamp = now_ms();
        let previous = current_setting(self.files).await?;
        let strength = request.strength.unwrap_or(previous.strength);
        let recipe = if request.recolour {
            Some(Recipe {
                palette: recolouring::palette(self.source, self.files).await?,
                strength,
            })
        } else {
            None
        };
        let original = fetched_original(&request.source, &folder, stamp).await?;
        let into = folder.join(format!("{stamp}.jpg"));
        let file = made_file(&original, into, recipe.as_ref()).await?;
        let made_for = recipe.map_or(Entry::Absent, |recipe| Entry::Text(recipe.made_for()));
        let entries = vec![
            ("file", text_entry(&file)),
            ("original", text_entry(&original)),
            ("origin", Entry::Text(request.origin())),
            ("recolour", Entry::Flag(request.recolour)),
            ("strength", Entry::Number(strength)),
            ("made_for", made_for),
        ];
        written(self.files, self.mode, WALLPAPER_TABLE, entries).await?;
        Ok([previous.file, previous.original]
            .into_iter()
            .flatten()
            .collect())
    }

    pub(super) async fn follow_set(&self, on: bool) -> Result<(), CmdError> {
        written(
            self.files,
            self.mode,
            WALLPAPER_TABLE,
            vec![("follow", Entry::Flag(on))],
        )
        .await
        .map(drop)
    }

    pub(super) async fn strength_set(&self, strength: f64) -> Result<(), CmdError> {
        let entries = vec![("strength", Entry::Number(strength))];
        written(self.files, self.mode, WALLPAPER_TABLE, entries)
            .await
            .map(drop)
    }
}

pub(super) async fn favourite_set(
    files: &SettingsFiles,
    scheme: &str,
    url: &str,
    on: bool,
) -> Result<(), CmdError> {
    let mut urls = current_setting(files)
        .await?
        .favourites
        .remove(scheme)
        .unwrap_or_default();
    urls.retain(|kept| kept != url);
    if on {
        urls.insert(0, url.to_string());
    }
    let entry = if urls.is_empty() {
        Entry::Absent
    } else {
        Entry::Texts(urls)
    };
    let files = files.clone();
    let scheme = scheme.to_string();
    tokio::task::spawn_blocking(move || {
        files.written(Mode::Save, FAVOURITES_TABLE, &[(scheme.as_str(), entry)])
    })
    .await
    .map_err(|error| blocking_failed(&error))?
    .map(drop)
    .map_err(|error| settings_failed(&error))
}

pub(super) async fn unused_swept(files: &SettingsFiles) {
    let folder = wallpaper_dir();
    let files = files.clone();
    let swept = tokio::task::spawn_blocking(move || state::swept(&folder, |file| files.uses(file)));
    if let Err(error) = swept.await {
        log::warn!("sweeping the wallpaper folder: {error}");
    }
}
