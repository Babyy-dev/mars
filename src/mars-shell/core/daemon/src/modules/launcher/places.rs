use std::collections::HashMap;
use std::collections::HashSet;
use std::ffi::OsString;
use std::fmt::Write;
use std::fs;
use std::fs::File;
use std::io;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;
use std::time::SystemTime;

use rusqlite::Connection;
use rusqlite::OpenFlags;
use rusqlite::Row as SqlRow;
use rusqlite::params_from_iter;
use thiserror::Error;

const PROFILES: &str = "profiles.ini";
const PLACES: &str = "places.sqlite";
const WAL_SUFFIX: &str = "-wal";
const PAGE_CACHE_KIB: i64 = 256;
const CANDIDATES: usize = 24;
const MICROSECONDS_PER_SECOND: f64 = 1e6;
const HISTORY_KEPT: Duration = Duration::from_hours(30 * 24);
const BOOKMARKED: &str = "SELECT p.url, COALESCE(NULLIF(b.title, ''), p.title) AS title, \
     p.last_visit_date, p.frecency FROM moz_bookmarks AS b JOIN moz_places AS p ON p.id = b.fk \
     WHERE b.type = 1";
const VISITED: &str = "SELECT url, title, last_visit_date, frecency FROM moz_places NOT INDEXED \
     WHERE hidden = 0 AND frecency > 0";

#[derive(Debug, Error)]
pub(super) enum PlacesError {
    #[error("{what} {}: {source}", path.display())]
    File {
        what: &'static str,
        path: PathBuf,
        source: io::Error,
    },
    #[error("{} is gone", .0.display())]
    Gone(PathBuf),
    #[error("{} changed while it was copied", .0.display())]
    ChangedWhileCopying(PathBuf),
    #[error("reading the copy of the browser's history: {0}")]
    Database(#[from] rusqlite::Error),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PageKind {
    Bookmark,
    History,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Page {
    pub url: String,
    pub title: String,
    pub visited: Option<f64>,
    pub kind: PageKind,
}

#[derive(Clone, Debug)]
pub(super) struct Snapshot {
    source: PathBuf,
    copy: PathBuf,
}

pub(super) struct Places {
    connection: Connection,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: SystemTime,
}

#[derive(Default)]
struct Section {
    name: String,
    values: HashMap<String, String>,
}

impl Snapshot {
    #[must_use]
    pub(super) fn locate(homes: &[PathBuf], copies: &Path) -> Option<Snapshot> {
        let source = homes.iter().find_map(|home| default_places(home))?;
        Some(Snapshot {
            source,
            copy: copies.join(PLACES),
        })
    }

    pub(super) fn open(&self) -> Result<Places, PlacesError> {
        self.refresh()?;
        let connection = Connection::open_with_flags(
            &self.copy,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        connection.pragma_update(None, "cache_size", -PAGE_CACHE_KIB)?;
        Ok(Places { connection })
    }

    fn refresh(&self) -> Result<(), PlacesError> {
        let source = stamp(&self.source)?.ok_or_else(|| PlacesError::Gone(self.source.clone()))?;
        if let Some(folder) = self.copy.parent() {
            fs::create_dir_all(folder).map_err(|error| file_error("making", folder, error))?;
        }
        let main_copied = stamp(&self.copy)? != Some(source);
        if main_copied {
            copy(&self.source, &self.copy)?;
        }
        let wal_source = wal_of(&self.source);
        let wal_copy = wal_of(&self.copy);
        let wal = stamp(&wal_source)?;
        let wal_copied = main_copied || stamp(&wal_copy)? != wal;
        if wal_copied {
            match wal {
                Some(_) => copy(&wal_source, &wal_copy)?,
                None => remove_if_present(&wal_copy)?,
            }
        }
        if stamp(&self.source)? != Some(source) {
            return Err(PlacesError::ChangedWhileCopying(self.source.clone()));
        }
        if main_copied {
            mark_copied(&self.copy, source)?;
        }
        if wal_copied && let Some(wal) = wal {
            mark_copied(&wal_copy, wal)?;
        }
        Ok(())
    }
}

impl Places {
    pub(super) fn find(&self, words: &[String]) -> Result<Vec<Page>, PlacesError> {
        let patterns: Vec<String> = words.iter().map(|word| like_pattern(word)).collect();
        let bookmarks = self.matching(BOOKMARKED, &patterns, PageKind::Bookmark)?;
        let recent = format!("{VISITED} AND last_visit_date >= {}", history_since());
        let history = self.matching(&recent, &patterns, PageKind::History)?;
        let mut seen = HashSet::new();
        let pages = bookmarks
            .into_iter()
            .chain(history)
            .filter(|page| seen.insert(page.url.clone()))
            .collect();
        Ok(pages)
    }

    fn matching(
        &self,
        pages: &str,
        patterns: &[String],
        kind: PageKind,
    ) -> Result<Vec<Page>, PlacesError> {
        let mut statement = self
            .connection
            .prepare(&matching_query(pages, patterns.len()))?;
        let found = statement
            .query_map(params_from_iter(patterns), |row| page_of(row, kind))?
            .collect::<Result<Vec<Page>, rusqlite::Error>>()?;
        Ok(found)
    }
}

fn matching_query(pages: &str, words: usize) -> String {
    let mut query = format!(
        "SELECT url, title, last_visit_date FROM ({pages}) \
         WHERE (url LIKE 'https:%' OR url LIKE 'http:%')"
    );
    for word in 1..=words {
        write!(
            query,
            " AND (title LIKE ?{word} ESCAPE '\\' OR url LIKE ?{word} ESCAPE '\\')"
        )
        .expect("writing to a String doesn't fail");
    }
    write!(query, " ORDER BY frecency DESC LIMIT {CANDIDATES}")
        .expect("writing to a String doesn't fail");
    query
}

fn page_of(row: &SqlRow, kind: PageKind) -> rusqlite::Result<Page> {
    let visited: Option<i64> = row.get(2)?;
    Ok(Page {
        url: row.get(0)?,
        title: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
        visited: visited.map(|microseconds| microseconds as f64 / MICROSECONDS_PER_SECOND),
        kind,
    })
}

fn history_since() -> u128 {
    SystemTime::now()
        .checked_sub(HISTORY_KEPT)
        .and_then(|since| since.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_micros())
}

fn like_pattern(word: &str) -> String {
    let mut pattern = String::from("%");
    for character in word.chars() {
        if matches!(character, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(character);
    }
    pattern.push('%');
    pattern
}

fn default_places(home: &Path) -> Option<PathBuf> {
    let profiles = fs::read_to_string(home.join(PROFILES)).ok()?;
    default_profiles(&profiles)
        .into_iter()
        .map(|profile| home.join(profile).join(PLACES))
        .find(|places| places.is_file())
}

fn default_profiles(profiles: &str) -> Vec<String> {
    let sections = sections(profiles);
    let installs = sections
        .iter()
        .filter(|section| section.name.starts_with("Install"))
        .filter_map(|section| section.values.get("Default"));
    let marked = sections
        .iter()
        .filter(|section| section.name.starts_with("Profile"))
        .filter(|section| {
            section
                .values
                .get("Default")
                .is_some_and(|value| value == "1")
        })
        .filter_map(|section| section.values.get("Path"));
    installs.chain(marked).cloned().collect()
}

fn sections(ini: &str) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();
    for line in ini.lines().map(str::trim) {
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            sections.push(Section {
                name: name.to_string(),
                ..Section::default()
            });
        } else if let (Some(section), Some((key, value))) =
            (sections.last_mut(), line.split_once('='))
        {
            section
                .values
                .insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    sections
}

fn wal_of(database: &Path) -> PathBuf {
    let mut name = OsString::from(database.as_os_str());
    name.push(WAL_SUFFIX);
    PathBuf::from(name)
}

fn stamp(path: &Path) -> Result<Option<Stamp>, PlacesError> {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(file_error("reading", path, error)),
    };
    let modified = metadata
        .modified()
        .map_err(|error| file_error("reading", path, error))?;
    Ok(Some(Stamp {
        len: metadata.len(),
        modified,
    }))
}

fn copy(from: &Path, to: &Path) -> Result<(), PlacesError> {
    fs::copy(from, to).map_err(|error| file_error("copying", from, error))?;
    Ok(())
}

fn remove_if_present(path: &Path) -> Result<(), PlacesError> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(file_error("removing", path, error))
        }
        _ => Ok(()),
    }
}

fn mark_copied(copy: &Path, source: Stamp) -> Result<(), PlacesError> {
    File::options()
        .write(true)
        .open(copy)
        .and_then(|file| file.set_modified(source.modified))
        .map_err(|error| file_error("stamping", copy, error))
}

fn file_error(what: &'static str, path: &Path, source: io::Error) -> PlacesError {
    PlacesError::File {
        what,
        path: path.to_path_buf(),
        source,
    }
}
