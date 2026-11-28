use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use thiserror::Error;

use crate::config::Job;
use crate::limits::Limits;
use crate::survey::{self, CachedFile, SurveyError};
use crate::totals::Totals;

const GRACE_PERIOD: Duration = Duration::from_hours(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Remove,
    DryRun,
}

#[derive(Debug, Default)]
pub(crate) struct Outcome {
    pub removed: Vec<CachedFile>,
    pub left: Totals,
    pub failures: Vec<RunError>,
}

#[derive(Debug, Error)]
pub(crate) enum RunError {
    #[error(transparent)]
    Survey(#[from] SurveyError),
    #[error("removing file {}: {source}", path.display())]
    RemovingFile { path: PathBuf, source: io::Error },
    #[error("removing folder {}: {source}", path.display())]
    RemovingFolder { path: PathBuf, source: io::Error },
}

enum Removal {
    Removed,
    Gone,
    Changed,
}

pub(crate) fn run_job(
    job: &Job,
    cache: &Path,
    mode: Mode,
    now: SystemTime,
) -> Result<Outcome, RunError> {
    let Some(survey) = survey::survey(&job.folder.under(cache))? else {
        return Ok(Outcome::default());
    };
    let mut files = survey.files_oldest_first;
    let mut left = Totals::of(&files);
    files.truncate(removal_count(&files, &job.limits, now, &mut left));
    let mut outcome = Outcome {
        removed: Vec::new(),
        left,
        failures: survey.failures.into_iter().map(RunError::from).collect(),
    };
    match mode {
        Mode::DryRun => outcome.removed = files,
        Mode::Remove => remove(files, &survey.subfolders_modified, now, &mut outcome),
    }
    Ok(outcome)
}

fn removal_count(
    files_oldest_first: &[CachedFile],
    limits: &Limits,
    now: SystemTime,
    left: &mut Totals,
) -> usize {
    let mut count = 0;
    for file in files_oldest_first {
        let unused_for = elapsed_since(file.last_used, now);
        let over_limit = limits.too_old(unused_for) || limits.exceeded_by(*left);
        if unused_for < GRACE_PERIOD || !over_limit {
            break;
        }
        left.subtract(file);
        count += 1;
    }
    count
}

fn elapsed_since(time: SystemTime, now: SystemTime) -> Duration {
    now.duration_since(time).unwrap_or_default()
}

fn remove(
    files: Vec<CachedFile>,
    subfolders_modified: &BTreeMap<PathBuf, SystemTime>,
    now: SystemTime,
    outcome: &mut Outcome,
) {
    let mut emptied = BTreeSet::new();
    for file in files {
        match remove_if_unchanged(&file, now) {
            Ok(Removal::Removed) => {
                emptied.extend(file.path.parent().map(Path::to_path_buf));
                outcome.removed.push(file);
            }
            Ok(Removal::Gone) => {}
            Ok(Removal::Changed) => outcome.left.add(&file),
            Err(source) => {
                outcome.left.add(&file);
                outcome.failures.push(RunError::RemovingFile {
                    path: file.path,
                    source,
                });
            }
        }
    }
    let deepest_first = emptied.iter().rev();
    for folder in deepest_first {
        remove_emptied(folder, subfolders_modified, now, &mut outcome.failures);
    }
}

fn remove_if_unchanged(file: &CachedFile, now: SystemTime) -> io::Result<Removal> {
    let metadata = match fs::symlink_metadata(&file.path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Removal::Gone),
        Err(error) => return Err(error),
    };
    let replaced = metadata.dev() != file.device || metadata.ino() != file.inode;
    if replaced || elapsed_since(survey::last_used(&metadata)?, now) < GRACE_PERIOD {
        return Ok(Removal::Changed);
    }
    match fs::remove_file(&file.path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Removal::Gone),
        result => result.map(|()| Removal::Removed),
    }
}

fn remove_emptied(
    start: &Path,
    subfolders_modified: &BTreeMap<PathBuf, SystemTime>,
    now: SystemTime,
    failures: &mut Vec<RunError>,
) {
    let mut folder = start;
    while let Some(modified) = subfolders_modified.get(folder) {
        if elapsed_since(*modified, now) < GRACE_PERIOD {
            return;
        }
        if let Err(source) = fs::remove_dir(folder) {
            let held_or_gone = matches!(
                source.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::DirectoryNotEmpty
            );
            if !held_or_gone {
                failures.push(RunError::RemovingFolder {
                    path: folder.to_path_buf(),
                    source,
                });
            }
            return;
        }
        let Some(parent) = folder.parent() else {
            return;
        };
        folder = parent;
    }
}
