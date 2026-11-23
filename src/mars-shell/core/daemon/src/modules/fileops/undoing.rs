use std::path::Path;

use rustix::fs::{CWD, RenameFlags};
use rustix::io::Errno;

use super::super::files::moving::MoveError;
use super::super::files::trash::{self, Mount, RestoreError};
use super::super::props::permissions::{Before, Handle};
use super::job::{Halt, ItemError, JobKind, Phase};
use super::mounts::MountKind;
use super::progress::Totals;
use super::removing::{self, name_text};
use super::tree_copy::Copier;
use super::tree_move;
use super::undo::{Fingerprint, UndoPlan, Undoable};
use super::walking::{Folder, Identity};
use super::work::Work;

pub(super) fn undo_all(work: &Work, plan: &UndoPlan) -> Result<(), Halt> {
    work.enter(Phase::Running);
    work.progress.set_totals(Totals {
        items: plan.items.len() as u64,
        bytes: 0,
    });
    let mounts = trash::mount_table();
    let (put_backs, others): (Vec<_>, Vec<_>) = plan
        .items
        .iter()
        .partition(|item| matches!(item, Undoable::Trashed(_)));
    for item in others.into_iter().chain(put_backs) {
        work.checkpoint()?;
        work.progress.set_current(name_text(item.shown_path()));
        match item {
            Undoable::Trashed(trashed) => put_back(work, trashed),
            Undoable::Mode {
                path,
                identity,
                before,
            } => mode_put_back(work, path, *identity, *before),
            Undoable::Placed {
                now_at,
                came_from,
                print,
            } => match plan.undoes {
                Some(JobKind::Move) => moved_back(work, now_at, came_from, *print)?,
                _ => put_aside(work, now_at, *print, &mounts),
            },
            Undoable::Made {
                path,
                print,
                folder: true,
            } => folder_removed(work, path, print.identity)?,
            Undoable::Made { path, print, .. } => put_aside(work, path, *print, &mounts),
            Undoable::Forever { path, print } => deleted_for_good(work, path, *print)?,
        }
        work.progress.add_item();
    }
    Ok(())
}

fn put_back(work: &Work, trashed: &trash::Trashed) {
    let path = &trashed.original;
    match trash::restored(trashed) {
        Ok(()) => {}
        Err(RestoreError::Gone) => work.problem(path, "changed", RestoreError::Gone.to_string()),
        Err(RestoreError::Move(MoveError::Taken)) => work.problem(
            path,
            "exists",
            "Another item has its name now, so it stays in the Trash".into(),
        ),
        Err(error) => work.problem(path, "failed", error.to_string()),
    }
}

fn mode_put_back(work: &Work, path: &Path, identity: Identity, before: Before) {
    let handle = Handle::at_path(path)
        .ok()
        .filter(|handle| Identity::of(&handle.stat) == identity);
    let Some(handle) = handle else {
        return changed(work, path);
    };
    if let Err(error) = handle.put_back(before) {
        work.problem(path, "failed", error.to_string());
    }
}

fn put_aside(work: &Work, now_at: &Path, print: Fingerprint, mounts: &[Mount]) {
    if Fingerprint::read(now_at).ok() != Some(print) {
        return changed(work, now_at);
    }
    match trash::usable_place(now_at, mounts) {
        Ok(place) => {
            if let Err(error) = trash::trashed(now_at, &place) {
                work.problem(now_at, "failed", error.to_string());
            }
        }
        Err(why) => {
            work.problem(
                now_at,
                "no_trash",
                format!("It can't go to the Trash: {why}"),
            );
            work.undoable(Undoable::Forever {
                path: now_at.to_path_buf(),
                print,
            });
        }
    }
}

fn folder_removed(work: &Work, path: &Path, identity: Identity) -> Result<(), Halt> {
    if Fingerprint::read(path).ok().map(|now| now.identity) != Some(identity) {
        changed(work, path);
        return Ok(());
    }
    match rustix::fs::rmdir(path) {
        Err(Errno::NOTEMPTY | Errno::EXIST) => {
            changed(work, path);
            Ok(())
        }
        outcome => work.noted(path, outcome.map_err(ItemError::from)),
    }
}

fn deleted_for_good(work: &Work, path: &Path, print: Fingerprint) -> Result<(), Halt> {
    if Fingerprint::read(path).ok() != Some(print) {
        changed(work, path);
        return Ok(());
    }
    let removed = Folder::holding(path)
        .map_err(ItemError::from)
        .and_then(|(folder, name)| removing::remove_tree(&folder, &name, Some(work)));
    work.noted(path, removed)
}

fn moved_back(
    work: &Work,
    now_at: &Path,
    came_from: &Path,
    print: Fingerprint,
) -> Result<(), Halt> {
    let same = Fingerprint::read(now_at).is_ok_and(|now| now.identity == print.identity);
    if !same {
        changed(work, now_at);
        return Ok(());
    }
    match rustix::fs::renameat_with(CWD, now_at, CWD, came_from, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(()),
        Err(Errno::EXIST) => {
            work.problem(
                came_from,
                "exists",
                "Another item has its old name now, so it stayed".into(),
            );
            Ok(())
        }
        Err(Errno::XDEV) => moved_across_back(work, now_at, came_from),
        Err(error) => work.noted(now_at, Err(ItemError::from(error))),
    }
}

fn moved_across_back(work: &Work, now_at: &Path, came_from: &Path) -> Result<(), Halt> {
    if now_at.file_name() != came_from.file_name() {
        work.problem(
            now_at,
            "failed",
            "It got a new name on arrival, so it can't go back across drives".into(),
        );
        return Ok(());
    }
    let into = came_from.parent().unwrap_or(Path::new("/"));
    let opened = Folder::holding(now_at).and_then(|found| Ok((found, Folder::open(into)?)));
    let ((from, name), into) = match opened {
        Ok(opened) => opened,
        Err(error) => return work.noted(now_at, Err(ItemError::from(error))),
    };
    let mut copier = Copier::new(work, MountKind::of(into.path.as_path()));
    let moved = tree_move::move_item(&mut copier, &from, &name, &into, None);
    if moved.is_err() {
        let cleaned = copier.placer.clean_up();
        work.noted(&into.path, cleaned)?;
    }
    moved
}

fn changed(work: &Work, path: &Path) {
    work.problem(
        path,
        "changed",
        "It changed since then, so it was left as it is".into(),
    );
}
