use std::fs::{self, Metadata};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::time::{Duration, SystemTime};

use crate::survey::{self, SurveyedFile};

const GRACE_PERIOD: Duration = Duration::from_hours(1);

pub(crate) enum Removal {
    Removed,
    Gone,
    Changed,
}

pub(crate) enum Recheck {
    Same(Metadata),
    Replaced,
    Gone,
}

#[must_use]
pub(crate) fn elapsed_since(time: SystemTime, now: SystemTime) -> Duration {
    now.duration_since(time).unwrap_or_default()
}

#[must_use]
pub(crate) fn in_grace(used: SystemTime, now: SystemTime) -> bool {
    elapsed_since(used, now) < GRACE_PERIOD
}

pub(crate) fn recheck(file: &SurveyedFile) -> io::Result<Recheck> {
    let metadata = match fs::symlink_metadata(&file.path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Recheck::Gone),
        Err(error) => return Err(error),
    };
    if metadata.dev() != file.device || metadata.ino() != file.inode {
        return Ok(Recheck::Replaced);
    }
    Ok(Recheck::Same(metadata))
}

pub(crate) fn remove_if_unchanged(file: &SurveyedFile, now: SystemTime) -> io::Result<Removal> {
    remove_if(file, |metadata| {
        Ok(!in_grace(survey::last_used(metadata)?, now))
    })
}

pub(crate) fn remove_if(
    file: &SurveyedFile,
    still_removable: impl FnOnce(&Metadata) -> io::Result<bool>,
) -> io::Result<Removal> {
    let metadata = match recheck(file)? {
        Recheck::Same(metadata) => metadata,
        Recheck::Replaced => return Ok(Removal::Changed),
        Recheck::Gone => return Ok(Removal::Gone),
    };
    if !still_removable(&metadata)? {
        return Ok(Removal::Changed);
    }
    match fs::remove_file(&file.path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Removal::Gone),
        result => result.map(|()| Removal::Removed),
    }
}
