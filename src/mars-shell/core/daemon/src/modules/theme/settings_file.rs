use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};

use rustix::fs::{FlockOperation, Mode, OFlags};
use thiserror::Error;
use toml_edit::{DocumentMut, Item, Table, TomlError};

use crate::util::xdg;

const FILE_NAME: &str = "settings.toml";
const THEME: &str = "theme";
const WALLPAPER: &str = "wallpaper";
const FAVOURITES: &str = "favourites";

#[derive(Debug, Error)]
pub(in crate::modules) enum SettingsError {
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("{} isn't TOML: {source}", path.display())]
    Broken { path: PathBuf, source: TomlError },
    #[error("{}: {name} isn't a table", path.display())]
    NotATable { path: PathBuf, name: String },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::modules) struct ThemeChoice {
    pub scheme: Option<String>,
    pub accent: Option<String>,
}

pub(in crate::modules) const DEFAULT_STRENGTH: f64 = 0.85;

#[derive(Clone, Debug, PartialEq)]
pub(in crate::modules) struct WallpaperSetting {
    pub file: Option<PathBuf>,
    pub original: Option<PathBuf>,
    pub origin: Option<String>,
    pub made_for: Option<String>,
    pub strength: f64,
    pub favourites: BTreeMap<String, Vec<String>>,
    pub recolour: bool,
    pub follow: bool,
}

impl Default for WallpaperSetting {
    fn default() -> WallpaperSetting {
        WallpaperSetting {
            file: None,
            original: None,
            origin: None,
            made_for: None,
            strength: DEFAULT_STRENGTH,
            favourites: BTreeMap::new(),
            recolour: false,
            follow: true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::modules) struct Settings {
    pub theme: ThemeChoice,
    pub wallpaper: WallpaperSetting,
}

#[must_use]
pub(in crate::modules) fn settings_path() -> PathBuf {
    xdg::dir("XDG_CONFIG_HOME", ".config")
        .join("mars")
        .join(FILE_NAME)
}

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> SettingsError + '_ {
    move |source| SettingsError::Io {
        path: path.to_path_buf(),
        source,
    }
}

fn document(path: &Path) -> Result<DocumentMut, SettingsError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(io_error(path)(error)),
    };
    text.parse().map_err(|source| SettingsError::Broken {
        path: path.to_path_buf(),
        source,
    })
}

fn text_in(table: Option<&Table>, key: &str) -> Option<String> {
    table?.get(key)?.as_str().map(String::from)
}

fn favourites_in(wallpaper: Option<&Table>) -> BTreeMap<String, Vec<String>> {
    let Some(favourites) = wallpaper
        .and_then(|table| table.get(FAVOURITES))
        .and_then(Item::as_table)
    else {
        return BTreeMap::new();
    };
    favourites
        .iter()
        .filter_map(|(scheme, urls)| {
            let urls: Vec<String> = urls
                .as_array()?
                .iter()
                .filter_map(|url| url.as_str().map(String::from))
                .collect();
            Some((scheme.to_string(), urls))
        })
        .collect()
}

fn number_in(table: Option<&Table>, key: &str) -> Option<f64> {
    let value = table?.get(key)?;
    value
        .as_float()
        .or_else(|| value.as_integer().map(|whole| whole as f64))
}

fn flag_in(table: Option<&Table>, key: &str) -> Option<bool> {
    table?.get(key)?.as_bool()
}

pub(in crate::modules) fn read_settings(path: &Path) -> Result<Settings, SettingsError> {
    Ok(settings_in(&document(path)?))
}

fn settings_in(document: &DocumentMut) -> Settings {
    let theme = document.get(THEME).and_then(Item::as_table);
    let wallpaper = document.get(WALLPAPER).and_then(Item::as_table);
    let defaults = WallpaperSetting::default();
    Settings {
        theme: ThemeChoice {
            scheme: text_in(theme, "scheme"),
            accent: text_in(theme, "accent"),
        },
        wallpaper: WallpaperSetting {
            file: text_in(wallpaper, "file").map(PathBuf::from),
            original: text_in(wallpaper, "original").map(PathBuf::from),
            origin: text_in(wallpaper, "origin"),
            made_for: text_in(wallpaper, "made_for"),
            strength: number_in(wallpaper, "strength").unwrap_or(defaults.strength),
            favourites: favourites_in(wallpaper),
            recolour: flag_in(wallpaper, "recolour").unwrap_or(defaults.recolour),
            follow: flag_in(wallpaper, "follow").unwrap_or(defaults.follow),
        },
    }
}

#[must_use]
pub(in crate::modules) fn settings_or_default(path: &Path) -> Settings {
    read_settings(path).unwrap_or_else(|error| {
        log::warn!("{error}");
        Settings::default()
    })
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::modules) enum Entry {
    Text(String),
    Flag(bool),
    Number(f64),
    Texts(Vec<String>),
    Absent,
}

pub(in crate::modules) fn update_table(
    path: &Path,
    table_name: &str,
    entries: &[(&str, Entry)],
) -> Result<Settings, SettingsError> {
    update_table_if(path, table_name, entries, |_| true).map(|updated| match updated {
        Update::Written(settings) | Update::Unchanged(settings) => settings,
    })
}

pub(in crate::modules) enum Update {
    Written(Settings),
    Unchanged(Settings),
}

pub(in crate::modules) fn update_table_if(
    path: &Path,
    table_name: &str,
    entries: &[(&str, Entry)],
    still_wanted: impl FnOnce(&Settings) -> bool,
) -> Result<Update, SettingsError> {
    let edit = Edit {
        path,
        when_missing: WhenMissing::StartEmpty,
        table_name,
        entries,
    };
    edited(&edit, still_wanted)
}

#[derive(Clone, Copy)]
pub(in crate::modules) enum WhenMissing<'seed> {
    StartEmpty,
    StartFrom(&'seed Path),
    Leave,
}

pub(in crate::modules) struct Edit<'edit> {
    pub path: &'edit Path,
    pub when_missing: WhenMissing<'edit>,
    pub table_name: &'edit str,
    pub entries: &'edit [(&'edit str, Entry)],
}

pub(super) fn locked_folder(path: &Path) -> Result<OwnedFd, SettingsError> {
    let folder = path.parent().expect("a settings file is in a folder");
    fs::create_dir_all(folder).map_err(io_error(folder))?;
    let folder_lock = rustix::fs::open(
        folder,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|errno| io_error(folder)(errno.into()))?;
    rustix::fs::flock(&folder_lock, FlockOperation::LockExclusive)
        .map_err(|errno| io_error(folder)(errno.into()))?;
    Ok(folder_lock)
}

pub(in crate::modules) fn edited(
    edit: &Edit<'_>,
    still_wanted: impl FnOnce(&Settings) -> bool,
) -> Result<Update, SettingsError> {
    let Edit {
        path,
        when_missing,
        table_name,
        entries,
    } = *edit;
    let folder_lock = locked_folder(path)?;
    let mut document = match (path.exists(), when_missing) {
        (true, _) | (false, WhenMissing::StartEmpty) => document(path)?,
        (false, WhenMissing::StartFrom(seed)) => document(seed)?,
        (false, WhenMissing::Leave) => return Ok(Update::Unchanged(Settings::default())),
    };
    let before = settings_in(&document);
    if !still_wanted(&before) {
        return Ok(Update::Unchanged(before));
    }
    let not_a_table = || SettingsError::NotATable {
        path: path.to_path_buf(),
        name: table_name.to_string(),
    };
    let mut table = document.as_table_mut();
    for part in table_name.split('.') {
        table = table
            .entry(part)
            .or_insert_with(toml_edit::table)
            .as_table_mut()
            .ok_or_else(not_a_table)?;
    }
    for (key, entry) in entries {
        match entry {
            Entry::Text(text) => table.insert(key, toml_edit::value(text.as_str())),
            Entry::Flag(flag) => table.insert(key, toml_edit::value(*flag)),
            Entry::Number(number) => table.insert(key, toml_edit::value(*number)),
            Entry::Texts(texts) => {
                let list: toml_edit::Array = texts.iter().map(String::as_str).collect();
                table.insert(key, toml_edit::value(list))
            }
            Entry::Absent => table.remove(key),
        };
    }
    replace_atomically(path, &document.to_string())?;
    drop(folder_lock);
    Ok(Update::Written(settings_in(&document)))
}

pub(super) fn copied_tables(to: &Path, from: &Path, names: &[&str]) -> Result<(), SettingsError> {
    let source = document(from)?;
    let folder_lock = locked_folder(to)?;
    let mut document = document(to)?;
    for name in names {
        match source.get(name) {
            Some(table) => {
                document.insert(name, table.clone());
            }
            None => {
                document.remove(name);
            }
        }
    }
    replace_atomically(to, &document.to_string())?;
    drop(folder_lock);
    Ok(())
}

fn replace_atomically(path: &Path, text: &str) -> Result<(), SettingsError> {
    let temporary = path.with_file_name(format!(".{FILE_NAME}.{}.tmp", std::process::id()));
    let written = fs::File::create(&temporary).and_then(|mut file| {
        file.write_all(text.as_bytes())?;
        file.sync_all()
    });
    let renamed = written.and_then(|()| fs::rename(&temporary, path));
    if let Err(error) = renamed {
        if let Err(cleanup) = fs::remove_file(&temporary) {
            log::debug!("{}: {cleanup}", temporary.display());
        }
        return Err(io_error(path)(error));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::env;

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("mars-settings-{}-{name}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        dir.join(FILE_NAME)
    }

    #[test]
    fn writing_one_table_keeps_the_others_and_their_comments() {
        let path = scratch("keep");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            "# mine\n[theme]\nscheme = \"nord\"\n\n[sound]\nlimit = 1.5 # loud\n[wallpaper]\nfollow = false\n",
        )
        .unwrap();
        let settings =
            update_table(&path, THEME, &[("accent", Entry::Text("green".into()))]).unwrap();
        assert_eq!(
            settings.theme,
            ThemeChoice {
                scheme: Some("nord".into()),
                accent: Some("green".into())
            }
        );
        assert!(!settings.wallpaper.follow);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("# mine"), "{text}");
        assert!(text.contains("limit = 1.5 # loud"), "{text}");
        let leftovers = fs::read_dir(path.parent().unwrap()).unwrap().count();
        assert_eq!(leftovers, 1, "no temporary file stays behind");
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_missing_file_is_made_and_defaults_fill_the_rest() {
        let path = scratch("new");
        let settings = update_table(
            &path,
            WALLPAPER,
            &[
                ("file", Entry::Text("/w/1.jpg".into())),
                ("recolour", Entry::Flag(true)),
            ],
        )
        .unwrap();
        assert_eq!(settings.wallpaper.file, Some(PathBuf::from("/w/1.jpg")));
        assert!(settings.wallpaper.recolour);
        assert!(settings.wallpaper.follow);
        assert_eq!(settings.theme, ThemeChoice::default());
        let cleared = update_table(&path, WALLPAPER, &[("recolour", Entry::Absent)]).unwrap();
        assert!(!cleared.wallpaper.recolour);
        assert!(!fs::read_to_string(&path).unwrap().contains("recolour"));
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_broken_file_is_never_overwritten() {
        let path = scratch("broken");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "[theme\nscheme = ").unwrap();
        let refused = update_table(&path, THEME, &[("scheme", Entry::Text("nord".into()))]);
        assert!(matches!(refused, Err(SettingsError::Broken { .. })));
        assert_eq!(fs::read_to_string(&path).unwrap(), "[theme\nscheme = ");
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
