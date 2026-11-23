use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use rustix::io::Errno;

use super::super::files::trash::INFO_SUFFIX;
use super::super::trash::lookup::{self, KnownTrash};
use super::job::{Halt, ItemError, Phase};
use super::progress::Totals;
use super::removing;
use super::trashed::{Opened, Refusal, TrashedItem};
use super::work::Work;

const DIRECTORY_SIZES: &str = "directorysizes";

pub(super) fn purge_all(
    work: &Work,
    known: impl Fn(&Path) -> Option<KnownTrash>,
) -> Result<(), Halt> {
    work.progress.set_totals(Totals {
        items: work.request.trashed.len() as u64,
        bytes: 0,
    });
    work.enter(Phase::Running);
    for item in &work.request.trashed {
        work.checkpoint()?;
        work.progress
            .set_current(Some(item.name.to_string_lossy().into_owned()));
        match purged(work, item, &known) {
            Err(refusal) => work.problem(&item.path(), refusal.code, refusal.msg),
            Ok(outcome) => work.noted(&item.path(), outcome)?,
        }
        work.progress.add_item();
    }
    Ok(())
}

fn purged(
    work: &Work,
    item: &TrashedItem,
    known: &impl Fn(&Path) -> Option<KnownTrash>,
) -> Result<Result<(), ItemError>, Refusal> {
    let trash = known(&item.trash).ok_or_else(Refusal::gone)?;
    let opened = Opened::of(&trash)?;
    if work.request.retrying && opened.lost(&item.name) {
        return Ok(Ok(()));
    }
    opened.holds(item)?;
    Ok(removed_with_info(work, &opened, &item.name))
}

fn removed_with_info(work: &Work, opened: &Opened, name: &OsStr) -> Result<(), ItemError> {
    removing::remove_tree(&opened.files, name, Some(work))?;
    opened.drop_info(name)?;
    Ok(())
}

pub(super) fn empty(work: &Work) -> Result<(), Halt> {
    let trashes = match work.request.sources.first() {
        Some(trash) => lookup::known(trash).into_iter().collect(),
        None => lookup::every(),
    };
    emptied(work, &trashes)
}

pub(super) fn emptied(work: &Work, trashes: &[KnownTrash]) -> Result<(), Halt> {
    work.enter(Phase::Scanning);
    let mut opened = Vec::new();
    for trash in trashes {
        work.checkpoint()?;
        match Opened::of(trash).and_then(|found| {
            let names = found.files.names().map_err(|_| Refusal::gone())?;
            Ok((found, names))
        }) {
            Ok(found) => opened.push((trash, found)),
            Err(refusal) => work.problem(&trash.path, refusal.code, refusal.msg),
        }
    }
    work.progress.set_totals(Totals {
        items: opened
            .iter()
            .map(|(_, (_, names))| names.len() as u64)
            .sum(),
        bytes: 0,
    });
    work.enter(Phase::Running);
    for (trash, (found, names)) in &opened {
        for name in names {
            work.checkpoint()?;
            work.progress
                .set_current(Some(name.to_string_lossy().into_owned()));
            let removed = removed_with_info(work, found, name);
            work.noted(&found.files.path_of(name), removed)?;
            work.progress.add_item();
        }
        let swept = left_info_swept(found).and_then(|()| sizes_dropped(&trash.path));
        work.noted(&trash.path, swept.map_err(ItemError::from))?;
    }
    Ok(())
}

fn left_info_swept(opened: &Opened) -> Result<(), Errno> {
    for info_name in opened.info.names()? {
        let Some(name) = info_name
            .as_bytes()
            .strip_suffix(INFO_SUFFIX.as_bytes())
            .map(OsStr::from_bytes)
        else {
            continue;
        };
        if opened.lost(name) {
            opened.drop_info(name)?;
        }
    }
    Ok(())
}

fn sizes_dropped(trash: &Path) -> Result<(), Errno> {
    match rustix::fs::unlink(trash.join(DIRECTORY_SIZES)) {
        Ok(()) | Err(Errno::NOENT) => Ok(()),
        Err(error) => Err(error),
    }
}
