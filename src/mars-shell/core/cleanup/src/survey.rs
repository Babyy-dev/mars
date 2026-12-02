use std::collections::BTreeMap;
use std::fs::{self, Metadata};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use thiserror::Error;

const BLOCK_BYTES: u64 = 512;

#[derive(Debug)]
pub(crate) struct SurveyedFile {
    pub path: PathBuf,
    pub bytes: u64,
    pub last_used: SystemTime,
    pub modified: SystemTime,
    pub device: u64,
    pub inode: u64,
}

#[derive(Debug, Default)]
pub(crate) struct Survey {
    pub files_oldest_first: Vec<SurveyedFile>,
    pub subfolders_modified: BTreeMap<PathBuf, SystemTime>,
    pub failures: Vec<SurveyError>,
}

#[derive(Debug, Error)]
pub(crate) enum SurveyError {
    #[error("{} is a symlink, not a real folder", path.display())]
    Symlinked { path: PathBuf },
    #[error("{} isn't a folder", path.display())]
    NotAFolder { path: PathBuf },
    #[error("reading {}: {source}", path.display())]
    Reading { path: PathBuf, source: io::Error },
}

struct Walk {
    device: u64,
    unread: Vec<PathBuf>,
    survey: Survey,
}

pub(crate) fn survey(root: &Path) -> Result<Option<Survey>, SurveyError> {
    let Some(metadata) = real_folder(root)? else {
        return Ok(None);
    };
    let mut walk = Walk {
        device: metadata.dev(),
        unread: vec![root.to_path_buf()],
        survey: Survey::default(),
    };
    while let Some(folder) = walk.unread.pop() {
        walk.read(&folder);
    }
    walk.survey
        .files_oldest_first
        .sort_by_key(|file| file.last_used);
    Ok(Some(walk.survey))
}

pub(crate) fn real_folder(root: &Path) -> Result<Option<Metadata>, SurveyError> {
    let metadata = match fs::symlink_metadata(root) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(SurveyError::Reading {
                path: root.to_path_buf(),
                source,
            });
        }
    };
    let path = root.to_path_buf();
    if metadata.is_symlink() {
        return Err(SurveyError::Symlinked { path });
    }
    if !metadata.is_dir() {
        return Err(SurveyError::NotAFolder { path });
    }
    Ok(Some(metadata))
}

pub(crate) fn surveyed_file(path: &Path, metadata: &Metadata) -> io::Result<SurveyedFile> {
    Ok(SurveyedFile {
        path: path.to_path_buf(),
        bytes: metadata.blocks().saturating_mul(BLOCK_BYTES),
        last_used: last_used(metadata)?,
        modified: metadata.modified()?,
        device: metadata.dev(),
        inode: metadata.ino(),
    })
}

pub(crate) fn last_used(metadata: &Metadata) -> io::Result<SystemTime> {
    Ok(metadata.accessed()?.max(metadata.modified()?))
}

impl Walk {
    fn read(&mut self, folder: &Path) {
        let Some(entries) = self.or_note_failure(folder, fs::read_dir(folder)) else {
            return;
        };
        for entry in entries {
            let Some(entry) = self.or_note_failure(folder, entry) else {
                continue;
            };
            let path = entry.path();
            let Some(metadata) = self.or_note_failure(&path, entry.metadata()) else {
                continue;
            };
            if metadata.dev() != self.device {
                continue;
            }
            if metadata.is_dir() {
                if let Some(modified) = self.or_note_failure(&path, metadata.modified()) {
                    self.survey
                        .subfolders_modified
                        .insert(path.clone(), modified);
                }
                self.unread.push(path);
            } else if metadata.is_file()
                && let Some(file) = self.or_note_failure(&path, surveyed_file(&path, &metadata))
            {
                self.survey.files_oldest_first.push(file);
            }
        }
    }

    fn or_note_failure<T>(&mut self, path: &Path, result: io::Result<T>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(source) => {
                self.survey.failures.push(SurveyError::Reading {
                    path: path.to_path_buf(),
                    source,
                });
                None
            }
        }
    }
}
