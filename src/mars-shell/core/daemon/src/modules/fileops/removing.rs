use std::ffi::OsStr;
use std::path::Path;

use rustix::fs::AtFlags;

use super::super::files::trash;
use super::job::{Halt, ItemError};
use super::undo::Undoable;
use super::walking::{self, Folder};
use super::work::Work;

pub(super) fn remove_tree(
    folder: &Folder,
    name: &OsStr,
    work: Option<&Work>,
) -> Result<(), ItemError> {
    if let Some(work) = work {
        work.checkpoint()?;
    }
    let stat = folder.stat_of(name)?;
    if !walking::is_folder(&stat) {
        rustix::fs::unlinkat(folder, name, AtFlags::empty())?;
        return Ok(());
    }
    let inside = folder.child(name)?;
    for child in inside.names()? {
        remove_tree(&inside, &child, work)?;
    }
    rustix::fs::unlinkat(folder, name, AtFlags::REMOVEDIR)?;
    Ok(())
}

pub(super) fn delete_all(work: &Work) -> Result<(), Halt> {
    for path in &work.request.sources {
        work.progress.set_current(name_text(path));
        let removed = Folder::holding(path)
            .map_err(ItemError::from)
            .and_then(|(folder, name)| remove_tree(&folder, &name, Some(work)));
        work.noted(path, gone_is_fine_on_retry(work, removed))?;
        work.journal_finished(path);
        work.progress.add_item();
    }
    Ok(())
}

pub(super) fn trash_all(work: &Work) -> Result<(), Halt> {
    let mounts = trash::mount_table();
    for path in &work.request.sources {
        work.checkpoint()?;
        work.progress.set_current(name_text(path));
        if work.request.retrying && path.symlink_metadata().is_err() {
            work.progress.add_item();
            continue;
        }
        match trash::usable_place(path, &mounts) {
            Err(why) => work.problem(path, "no_trash", format!("It can't go to the Trash: {why}")),
            Ok(place) => {
                let moved = trash::trashed(path, &place)
                    .map(|trashed| work.undoable(Undoable::Trashed(trashed)))
                    .map_err(ItemError::from);
                work.noted(path, moved)?;
                work.journal_finished(path);
            }
        }
        work.progress.add_item();
    }
    Ok(())
}

fn gone_is_fine_on_retry(work: &Work, outcome: Result<(), ItemError>) -> Result<(), ItemError> {
    match outcome {
        Err(ItemError::Problem { code: "gone", .. }) if work.request.retrying => Ok(()),
        other => other,
    }
}

#[must_use]
pub(super) fn name_text(path: &Path) -> Option<String> {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
}
