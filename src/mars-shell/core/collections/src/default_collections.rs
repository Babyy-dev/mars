use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use thiserror::Error;
use toml_edit::{DocumentMut, Item, Table, TomlError};

use crate::collection::COLLECTION_FORMS;

pub const BASE_FILE: &str = "base.toml";
pub const SCHEME_EXTENSION: &str = "toml";
const SCHEMES_FOLDER: &str = "schemes";
const RECOLOUR: &str = "recolour";
const WALLPAPERS: &str = "wallpapers";

#[derive(Debug, Error)]
pub enum ThemeFileError {
    #[error("{}: {source}", path.display())]
    Unreadable { path: PathBuf, source: io::Error },
    #[error("{} isn't TOML: {source}", path.display())]
    Broken { path: PathBuf, source: TomlError },
    #[error("{}: {key} isn't a list of {forms}", path.display(), forms = COLLECTION_FORMS)]
    NotAList { path: PathBuf, key: &'static str },
}

#[must_use]
pub fn schemes_dir(theme: &Path) -> PathBuf {
    theme.join(SCHEMES_FOLDER)
}

pub fn scheme_files(theme: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(schemes_dir(theme))? {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == SCHEME_EXTENSION)
        {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

pub struct DefaultCollections {
    pub names: BTreeSet<String>,
    pub skipped_schemes: Vec<ThemeFileError>,
}

#[must_use]
pub fn string_list(item: Option<&Item>) -> Option<Vec<String>> {
    let Some(item) = item else {
        return Some(Vec::new());
    };
    item.as_array()?
        .iter()
        .map(|value| value.as_str().map(String::from))
        .collect()
}

#[must_use]
pub fn recolour_collections(base: &Table) -> Option<Vec<String>> {
    string_list(base.get(RECOLOUR))
}

#[must_use]
pub fn scheme_collections(scheme: &Table) -> Option<Vec<String>> {
    string_list(scheme.get(WALLPAPERS))
}

fn collections_in(path: &Path, key: &'static str) -> Result<Vec<String>, ThemeFileError> {
    let text = fs::read_to_string(path).map_err(|source| ThemeFileError::Unreadable {
        path: path.to_path_buf(),
        source,
    })?;
    let document: DocumentMut = text.parse().map_err(|source| ThemeFileError::Broken {
        path: path.to_path_buf(),
        source,
    })?;
    string_list(document.get(key)).ok_or_else(|| ThemeFileError::NotAList {
        path: path.to_path_buf(),
        key,
    })
}

pub fn default_collections(theme: &Path) -> Result<DefaultCollections, ThemeFileError> {
    let mut names: BTreeSet<String> = collections_in(&theme.join(BASE_FILE), RECOLOUR)?
        .into_iter()
        .collect();
    let schemes = scheme_files(theme).map_err(|source| ThemeFileError::Unreadable {
        path: schemes_dir(theme),
        source,
    })?;
    let mut skipped_schemes = Vec::new();
    for scheme in schemes {
        match collections_in(&scheme, WALLPAPERS) {
            Ok(collections) => names.extend(collections),
            Err(error) => skipped_schemes.push(error),
        }
    }
    Ok(DefaultCollections {
        names,
        skipped_schemes,
    })
}

#[cfg(test)]
mod tests {
    use std::env;

    use super::*;

    fn theme(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!(
            "mars-default-collections-{}-{name}",
            std::process::id()
        ));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(schemes_dir(&dir)).unwrap();
        fs::write(dir.join(BASE_FILE), "recolour = [\"alice/walls\"]\n").unwrap();
        fs::write(
            schemes_dir(&dir).join("nord.toml"),
            "name = \"Nord\"\nwallpapers = [\"bob/nordic\", \"alice/walls\"]\n",
        )
        .unwrap();
        fs::write(schemes_dir(&dir).join("plain.toml"), "name = \"Plain\"\n").unwrap();
        fs::write(schemes_dir(&dir).join("notes.txt"), "wallpapers = 1").unwrap();
        dir
    }

    #[test]
    fn the_recolour_list_and_every_schemes_wallpapers_are_offered_once_each() {
        let dir = theme("union");
        let offered = default_collections(&dir).unwrap();
        let names: Vec<String> = offered.names.into_iter().collect();
        assert_eq!(names, ["alice/walls", "bob/nordic"]);
        assert!(offered.skipped_schemes.is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_scheme_that_cant_be_read_is_skipped_and_reported() {
        let dir = theme("broken");
        fs::write(
            schemes_dir(&dir).join("typo.toml"),
            "wallpapers = \"x/y\"\n",
        )
        .unwrap();
        let offered = default_collections(&dir).unwrap();
        let names: Vec<String> = offered.names.into_iter().collect();
        assert_eq!(names, ["alice/walls", "bob/nordic"]);
        assert!(matches!(
            offered.skipped_schemes.as_slice(),
            [ThemeFileError::NotAList {
                key: WALLPAPERS,
                ..
            }]
        ));
        fs::write(schemes_dir(&dir).join("typo.toml"), "name = \"Typo\n").unwrap();
        assert!(matches!(
            default_collections(&dir)
                .unwrap()
                .skipped_schemes
                .as_slice(),
            [ThemeFileError::Broken { .. }]
        ));
        fs::write(dir.join(BASE_FILE), "recolour = \"x/y\"\n").unwrap();
        assert!(matches!(
            default_collections(&dir),
            Err(ThemeFileError::NotAList { key: RECOLOUR, .. })
        ));
        fs::remove_dir_all(&dir).unwrap();
    }
}
