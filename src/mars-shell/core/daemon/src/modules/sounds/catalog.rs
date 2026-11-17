use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use thiserror::Error;
use toml_edit::{DocumentMut, Item, Table, TableLike, TomlError, Value as TomlValue};

use super::events::{EventId, KEY_PRESS, POINTER_CLICK};
use crate::modules::clicks::{Cuts, Role};
use crate::util::http::{self, Quoting};

pub(super) const FREEDESKTOP: &str = "freedesktop";
const CATALOG_EXTENSION: &str = "toml";
const RAW_FILES: &str = "https://raw.githubusercontent.com";
const READ_AS_THEY_ARE: [&str; 3] = ["oga", "ogg", "wav"];
pub(super) const CONVERTED_EXTENSION: &str = "oga";
const CUT_RECIPE: &str = "by-sample-count";
const KEY_ROLES: [Role; 5] = [
    Role::Press,
    Role::Release,
    Role::Space,
    Role::Enter,
    Role::Backspace,
];
const CLICK_ROLES: [Role; 3] = [Role::Press, Role::Release, Role::Right];

#[derive(Debug, Error)]
pub(super) enum CatalogError {
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("{} isn't TOML: {source}", path.display())]
    Broken { path: PathBuf, source: TomlError },
    #[error("{}: {what}", path.display())]
    Wrong { path: PathBuf, what: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Cut {
    pub start: Duration,
    pub length: Duration,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Remote {
    pub url: String,
    pub cut: Option<Cut>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Source {
    Installed(PathBuf),
    Remote(Remote),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Origin {
    Installed(PathBuf),
    Repo { repo: String, commit: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Piece {
    path: String,
    cut: Option<Cut>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Theme {
    pub name: String,
    origin: Origin,
    sounds: BTreeMap<EventId, Piece>,
    variants: BTreeMap<EventId, Cuts<Piece>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Catalog {
    themes: BTreeMap<String, Theme>,
}

impl Remote {
    #[must_use]
    pub(super) fn key(&self) -> String {
        let described = match self.cut {
            Some(cut) => format!(
                "{}#{}+{}~{CUT_RECIPE}",
                self.url,
                cut.start.as_millis(),
                cut.length.as_millis()
            ),
            None => self.url.clone(),
        };
        http::hex(&Sha1::digest(described.as_bytes()))
    }

    fn own_extension(&self) -> Option<&str> {
        let name = self.url.rsplit('/').next()?;
        let (_, extension) = name.rsplit_once('.')?;
        Some(extension)
    }

    #[must_use]
    pub(super) fn needs_converting(&self) -> bool {
        self.cut.is_some()
            || !self
                .own_extension()
                .is_some_and(|extension| READ_AS_THEY_ARE.contains(&extension))
    }

    #[must_use]
    pub(super) fn extension(&self) -> &str {
        match self.own_extension() {
            Some(extension) if !self.needs_converting() => extension,
            _ => CONVERTED_EXTENSION,
        }
    }
}

impl Theme {
    fn piece(&self, event: EventId) -> Option<&Piece> {
        self.sounds
            .get(&event)
            .or_else(|| self.sounds.get(&event.stand_in()?))
    }

    fn source(&self, event: EventId) -> Option<Source> {
        Some(self.located(self.piece(event)?))
    }

    fn variants(&self, event: EventId) -> Option<Cuts<Source>> {
        let pieces = self.variants.get(&event)?;
        Some(pieces.map(|piece| self.located(piece)))
    }

    fn located(&self, piece: &Piece) -> Source {
        match &self.origin {
            Origin::Installed(dir) => Source::Installed(dir.join(&piece.path)),
            Origin::Repo { repo, commit } => Source::Remote(Remote {
                url: format!(
                    "{RAW_FILES}/{repo}/{commit}/{}",
                    http::quote(&piece.path, Quoting::Path)
                ),
                cut: piece.cut,
            }),
        }
    }
}

impl Catalog {
    #[must_use]
    pub(super) fn read(dir: &Path) -> Catalog {
        let Ok(entries) = fs::read_dir(dir) else {
            log::warn!("no sound themes in {}", dir.display());
            return Catalog::default();
        };
        let mut themes = BTreeMap::new();
        for path in entries.filter_map(Result::ok).map(|entry| entry.path()) {
            let Some(id) = theme_id(&path) else { continue };
            match theme_at(&path) {
                Ok(theme) => {
                    themes.insert(id, theme);
                }
                Err(error) => log::warn!("skipping a sound theme: {error}"),
            }
        }
        Catalog { themes }
    }

    #[must_use]
    pub(super) fn has(&self, theme: &str) -> bool {
        self.themes.contains_key(theme)
    }

    #[must_use]
    pub(super) fn source(&self, theme: &str, event: EventId) -> Option<Source> {
        self.themes.get(theme)?.source(event)
    }

    #[must_use]
    pub(super) fn variants(&self, theme: &str, event: EventId) -> Option<Cuts<Source>> {
        self.themes.get(theme)?.variants(event)
    }

    #[must_use]
    pub(super) fn listing(&self) -> Value {
        let mut themes: Vec<(&String, &Theme)> = self.themes.iter().collect();
        themes.sort_by_key(|(id, theme)| (id.as_str() != FREEDESKTOP, theme.name.to_lowercase()));
        let themes: Vec<Value> = themes
            .into_iter()
            .map(|(id, theme)| {
                let sounds: Vec<&str> = theme.sounds.keys().map(|event| event.as_str()).collect();
                json!({"id": id, "name": theme.name, "sounds": sounds})
            })
            .collect();
        let events: Vec<&str> = EventId::all().map(EventId::as_str).collect();
        json!({"events": events, "themes": themes})
    }
}

fn theme_id(path: &Path) -> Option<String> {
    if path.extension()? != CATALOG_EXTENSION {
        return None;
    }
    let id = path.file_stem()?.to_str()?;
    let fits = !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    fits.then(|| id.to_string())
}

fn theme_at(path: &Path) -> Result<Theme, CatalogError> {
    let text = fs::read_to_string(path).map_err(|source| CatalogError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let document: DocumentMut = text.parse().map_err(|source| CatalogError::Broken {
        path: path.to_path_buf(),
        source,
    })?;
    let wrong = |what: &str| CatalogError::Wrong {
        path: path.to_path_buf(),
        what: what.to_string(),
    };
    let text_of = |key: &str| document.get(key).and_then(Item::as_str).map(String::from);
    let name = text_of("name").ok_or_else(|| wrong("no name"))?;
    let origin = match (text_of("dir"), text_of("repo"), text_of("commit")) {
        (Some(dir), None, None) => Origin::Installed(PathBuf::from(dir)),
        (None, Some(repo), Some(commit)) => Origin::Repo { repo, commit },
        _ => return Err(wrong("needs either dir, or repo and commit")),
    };
    let listed = document
        .get("sounds")
        .and_then(Item::as_table)
        .ok_or_else(|| wrong("no [sounds] table"))?;
    Ok(Theme {
        name,
        origin,
        sounds: pieces(listed).map_err(|what| wrong(&what))?,
        variants: all_variants(&document).map_err(|what| wrong(&what))?,
    })
}

fn roles_of(event: EventId) -> Option<&'static [Role]> {
    match event.as_str() {
        KEY_PRESS => Some(&KEY_ROLES),
        POINTER_CLICK => Some(&CLICK_ROLES),
        _ => None,
    }
}

fn all_variants(document: &DocumentMut) -> Result<BTreeMap<EventId, Cuts<Piece>>, String> {
    let Some(listed) = document.get("variants").and_then(Item::as_table_like) else {
        return Ok(BTreeMap::new());
    };
    let mut variants = BTreeMap::new();
    for (event, item) in listed.iter() {
        let Some((id, roles)) = EventId::known(event).and_then(|id| Some((id, roles_of(id)?)))
        else {
            log::debug!("a sound theme has variants of {event}, which nothing plays");
            continue;
        };
        let table = item
            .as_table_like()
            .ok_or_else(|| format!("variants.{event}: a table of cuts"))?;
        let cuts = cuts_in(table, roles).map_err(|what| format!("variants.{event}.{what}"))?;
        variants.insert(id, cuts);
    }
    Ok(variants)
}

fn cuts_in(table: &dyn TableLike, roles: &[Role]) -> Result<Cuts<Piece>, String> {
    let item = |role: Role| {
        roles
            .contains(&role)
            .then(|| table.get(role.as_str()))
            .flatten()
    };
    let pool = |role: Role| -> Result<Vec<Piece>, String> {
        let Some(listed) = item(role) else {
            return Ok(Vec::new());
        };
        let pieces: Option<Vec<Piece>> = listed
            .as_array()
            .and_then(|array| array.iter().map(piece_of_value).collect());
        pieces.ok_or_else(|| format!("{}: a list of cuts", role.as_str()))
    };
    let one = |role: Role| -> Result<Option<Piece>, String> {
        item(role)
            .map(|listed| piece_of(listed).ok_or_else(|| format!("{}: a cut", role.as_str())))
            .transpose()
    };
    let press = pool(Role::Press)?;
    if press.is_empty() {
        return Err("press: at least one cut".into());
    }
    Ok(Cuts {
        press,
        release: pool(Role::Release)?,
        space: one(Role::Space)?,
        enter: one(Role::Enter)?,
        backspace: one(Role::Backspace)?,
        right: one(Role::Right)?,
    })
}

fn pieces(listed: &Table) -> Result<BTreeMap<EventId, Piece>, String> {
    let mut sounds = BTreeMap::new();
    for (event, value) in listed {
        let Some(id) = EventId::known(event) else {
            log::debug!("a sound theme names {event}, which nothing plays");
            continue;
        };
        let piece = piece_of(value)
            .ok_or_else(|| format!("{event}: a path or {{path, start_ms, length_ms}}"))?;
        sounds.insert(id, piece);
    }
    Ok(sounds)
}

fn whole_file(path: &str) -> Piece {
    Piece {
        path: path.to_string(),
        cut: None,
    }
}

fn piece_of(item: &Item) -> Option<Piece> {
    match item.as_str() {
        Some(path) => Some(whole_file(path)),
        None => piece_in(item.as_table_like()?),
    }
}

fn piece_of_value(value: &TomlValue) -> Option<Piece> {
    match value.as_str() {
        Some(path) => Some(whole_file(path)),
        None => piece_in(value.as_inline_table()?),
    }
}

fn piece_in(table: &dyn TableLike) -> Option<Piece> {
    let path = table.get("path")?.as_str()?;
    let millis = |key: &str| {
        let Some(item) = table.get(key) else {
            return Ok(None);
        };
        let whole = item.as_integer().ok_or(())?;
        u64::try_from(whole)
            .map(|whole| Some(Duration::from_millis(whole)))
            .map_err(|_| ())
    };
    let cut = match (millis("start_ms").ok()?, millis("length_ms").ok()?) {
        (Some(start), Some(length)) => Some(Cut { start, length }),
        (None, None) => None,
        _ => return None,
    };
    Some(Piece {
        path: path.to_string(),
        cut,
    })
}
