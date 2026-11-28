use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};

use thiserror::Error;
use toml_edit::{DocumentMut, Item, Table, TomlError};

use crate::limits::Limits;
use crate::relative_folder::{FolderError, RelativeFolder};

const DEFAULTS_FILE: &str = "mars/cleanup.toml";
const SETTINGS_FILE: &str = "mars/settings.toml";
const JOBS: &str = "job";
const NAME: &str = "name";
const FOLDER: &str = "folder";

pub(crate) struct Job {
    pub name: String,
    pub folder: RelativeFolder,
    pub limits: Limits,
}

#[derive(Default)]
pub(crate) struct Config {
    pub jobs: Vec<Job>,
    pub rejected: Vec<JobError>,
    pub unmatched_overrides: Vec<String>,
}

#[derive(Debug, Error)]
pub(crate) enum ConfigError {
    #[error("{} is missing", path.display())]
    Missing { path: PathBuf },
    #[error("{}: {source}", path.display())]
    Unreadable { path: PathBuf, source: io::Error },
    #[error("{} isn't TOML: {source}", path.display())]
    Broken { path: PathBuf, source: TomlError },
    #[error("{}: only [[job]] tables belong here", path.display())]
    NotJobs { path: PathBuf },
    #[error("{}: cleanup must hold [cleanup.<name>] tables", path.display())]
    NotOverrides { path: PathBuf },
}

#[derive(Debug, Error)]
#[error("{}, job {job}: {problem}", file.display())]
pub(crate) struct JobError {
    file: PathBuf,
    job: String,
    problem: Problem,
}

#[derive(Debug, Error)]
enum Problem {
    #[error("{0} is missing")]
    Missing(String),
    #[error("{0} isn't text")]
    NotText(String),
    #[error("name must be lowercase letters, digits and -")]
    BadName,
    #[error("another job has this name")]
    DuplicateName,
    #[error(transparent)]
    Folder(#[from] FolderError),
    #[error("unknown key {0}")]
    UnknownKey(String),
    #[error("{0} must be a whole number above 0")]
    NotPositive(String),
    #[error("no limit is set: max_megabytes, max_files or max_age_days")]
    NoLimit,
    #[error("the override isn't a table")]
    OverrideNotATable,
}

pub(crate) fn read(config_dir: &Path) -> Result<Config, ConfigError> {
    let defaults_path = config_dir.join(DEFAULTS_FILE);
    let settings_path = config_dir.join(SETTINGS_FILE);
    let defaults = read_document(&defaults_path)?.ok_or_else(|| ConfigError::Missing {
        path: defaults_path.clone(),
    })?;
    let settings = read_document(&settings_path)?.unwrap_or_default();
    let tables = job_tables(&defaults).ok_or_else(|| ConfigError::NotJobs {
        path: defaults_path.clone(),
    })?;
    let mut overrides = override_items(&settings).ok_or_else(|| ConfigError::NotOverrides {
        path: settings_path.clone(),
    })?;
    let mut names = BTreeSet::new();
    let mut config = Config::default();
    for (position, table) in tables.into_iter().enumerate() {
        let name = table.get(NAME).and_then(Item::as_str);
        let override_item = name.and_then(|name| overrides.remove(name));
        let rejected = |file: &Path, problem: Problem| JobError {
            file: file.to_path_buf(),
            job: name.map_or_else(|| format!("#{}", position + 1), str::to_string),
            problem,
        };
        if name.is_some_and(|name| !names.insert(name)) {
            config
                .rejected
                .push(rejected(&defaults_path, Problem::DuplicateName));
            continue;
        }
        let mut job = match job_from(table) {
            Ok(job) => job,
            Err(problem) => {
                config.rejected.push(rejected(&defaults_path, problem));
                continue;
            }
        };
        if let Some(item) = override_item
            && let Err(problem) = apply_override(&mut job.limits, item)
        {
            config.rejected.push(rejected(&settings_path, problem));
            continue;
        }
        config.jobs.push(job);
    }
    config.unmatched_overrides = overrides.into_keys().map(str::to_string).collect();
    Ok(config)
}

fn read_document(path: &Path) -> Result<Option<DocumentMut>, ConfigError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(ConfigError::Unreadable {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let document: DocumentMut = text.parse().map_err(|source| ConfigError::Broken {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(Some(document))
}

fn job_tables(document: &DocumentMut) -> Option<Vec<&Table>> {
    if document.iter().any(|(key, _)| key != JOBS) {
        return None;
    }
    let Some(item) = document.get(JOBS) else {
        return Some(Vec::new());
    };
    Some(item.as_array_of_tables()?.iter().collect())
}

fn override_items(document: &DocumentMut) -> Option<BTreeMap<&str, &Item>> {
    let Some(item) = document.get("cleanup") else {
        return Some(BTreeMap::new());
    };
    Some(item.as_table_like()?.iter().collect())
}

fn job_from(table: &Table) -> Result<Job, Problem> {
    let name = text_in(table, NAME)?;
    let allowed = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
    if name.is_empty() || !name.bytes().all(allowed) {
        return Err(Problem::BadName);
    }
    let folder: RelativeFolder = text_in(table, FOLDER)?.parse()?;
    let mut limits = Limits::default();
    for (key, item) in table {
        if key != NAME && key != FOLDER {
            set_limit(&mut limits, key, item)?;
        }
    }
    if limits == Limits::default() {
        return Err(Problem::NoLimit);
    }
    Ok(Job {
        name: name.to_string(),
        folder,
        limits,
    })
}

fn apply_override(limits: &mut Limits, item: &Item) -> Result<(), Problem> {
    let table = item.as_table_like().ok_or(Problem::OverrideNotATable)?;
    for (key, item) in table.iter() {
        set_limit(limits, key, item)?;
    }
    Ok(())
}

fn text_in<'table>(table: &'table Table, key: &str) -> Result<&'table str, Problem> {
    let item = table
        .get(key)
        .ok_or_else(|| Problem::Missing(key.to_string()))?;
    item.as_str()
        .ok_or_else(|| Problem::NotText(key.to_string()))
}

fn set_limit(limits: &mut Limits, key: &str, item: &Item) -> Result<(), Problem> {
    let limit = match key {
        "max_megabytes" => &mut limits.megabytes,
        "max_files" => &mut limits.files,
        "max_age_days" => &mut limits.age_days,
        _ => return Err(Problem::UnknownKey(key.to_string())),
    };
    let value = item
        .as_integer()
        .and_then(|integer| u64::try_from(integer).ok())
        .and_then(NonZeroU64::new)
        .ok_or_else(|| Problem::NotPositive(key.to_string()))?;
    *limit = Some(value);
    Ok(())
}
