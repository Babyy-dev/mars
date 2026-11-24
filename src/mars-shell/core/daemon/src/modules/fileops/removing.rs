use std::ffi::OsStr;
use std::path::Path;

use std::os::fd::{AsFd, AsRawFd};

use rustix::fs::{AtFlags, Mode, OFlags, Stat};
use rustix::io::Errno;

use super::super::files::trash::{self, Untrashable};
use super::job::{Halt, ItemError};
use super::undo::{Removal, Undoable};
use super::walking::Folder;
use super::work::Work;
use crate::util::fingerprint::Fingerprint;

const OWNER_ALL: u32 = 0o700;
const PERMISSION_BITS: u32 = 0o7777;

pub(super) trait Keeper {
    fn keeps(&mut self, folder: &Folder, name: &OsStr, print: &Fingerprint) -> bool;

    fn missed(&mut self, folder: &Folder, name: &OsStr, error: Errno) -> Result<bool, ItemError>;
}

struct KeepNothing;

impl Keeper for KeepNothing {
    fn keeps(&mut self, _folder: &Folder, _name: &OsStr, _print: &Fingerprint) -> bool {
        false
    }

    fn missed(&mut self, _folder: &Folder, _name: &OsStr, error: Errno) -> Result<bool, ItemError> {
        Err(error.into())
    }
}

struct UnlockOwnFolders<'job> {
    work: Option<&'job Work>,
}

impl Keeper for UnlockOwnFolders<'_> {
    fn keeps(&mut self, _folder: &Folder, _name: &OsStr, _print: &Fingerprint) -> bool {
        false
    }

    fn missed(&mut self, folder: &Folder, name: &OsStr, error: Errno) -> Result<bool, ItemError> {
        let unlocked_parent = error == Errno::ACCESS && unlocked(folder);
        let unlocked_own = error == Errno::ACCESS && unlocked_folder_named(folder, name);
        if !unlocked_parent && !unlocked_own {
            return Err(error.into());
        }
        let work = self.work;
        removed_unless_kept(folder, name, work, self)
    }
}

pub(super) fn remove_tree(
    folder: &Folder,
    name: &OsStr,
    work: Option<&Work>,
) -> Result<(), ItemError> {
    removed_unless_kept(folder, name, work, &mut KeepNothing).map(drop)
}

pub(super) fn remove_tree_unlocking(
    folder: &Folder,
    name: &OsStr,
    work: &Work,
) -> Result<(), ItemError> {
    let mut keeper = UnlockOwnFolders { work: Some(work) };
    removed_unless_kept(folder, name, Some(work), &mut keeper).map(drop)
}

fn unlocked_folder_named(folder: &Folder, name: &OsStr) -> bool {
    rustix::fs::openat(
        folder,
        name,
        OFlags::PATH | OFlags::NOFOLLOW | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .is_ok_and(unlocked)
}

fn unlocked(folder: impl AsFd) -> bool {
    let owned_but_locked = |stat: &Stat| {
        stat.st_uid == rustix::process::geteuid().as_raw() && stat.st_mode & OWNER_ALL != OWNER_ALL
    };
    let Ok(before) = rustix::fs::fstat(&folder) else {
        return false;
    };
    if !owned_but_locked(&before) {
        return false;
    }
    let by_fd = format!("/proc/self/fd/{}", folder.as_fd().as_raw_fd());
    let mode = Mode::from_raw_mode((before.st_mode | OWNER_ALL) & PERMISSION_BITS);
    rustix::fs::chmod(by_fd, mode).is_ok()
        && rustix::fs::fstat(&folder).is_ok_and(|after| !owned_but_locked(&after))
}

pub(super) fn removed_unless_kept(
    folder: &Folder,
    name: &OsStr,
    work: Option<&Work>,
    keeper: &mut impl Keeper,
) -> Result<bool, ItemError> {
    if let Some(work) = work {
        work.checkpoint()?;
    }
    let print = match Fingerprint::read_at(folder, name) {
        Ok(print) => print,
        Err(error) => return keeper.missed(folder, name, error),
    };
    if keeper.keeps(folder, name, &print) {
        return Ok(false);
    }
    if print.is_folder() {
        return emptied_and_removed(folder, name, work, keeper);
    }
    match rustix::fs::unlinkat(folder, name, AtFlags::empty()) {
        Ok(()) => Ok(true),
        Err(error) => keeper.missed(folder, name, error),
    }
}

fn emptied_and_removed(
    folder: &Folder,
    name: &OsStr,
    work: Option<&Work>,
    keeper: &mut impl Keeper,
) -> Result<bool, ItemError> {
    let listed = folder
        .child(name)
        .and_then(|inside| Ok((inside.names()?, inside)));
    let (names, inside) = match listed {
        Ok(listed) => listed,
        Err(error) => return keeper.missed(folder, name, error),
    };
    let mut emptied = true;
    for child in names {
        emptied &= removed_unless_kept(&inside, &child, work, keeper)?;
    }
    if !emptied {
        return Ok(false);
    }
    match rustix::fs::unlinkat(folder, name, AtFlags::REMOVEDIR) {
        Ok(()) => Ok(true),
        Err(error) => keeper.missed(folder, name, error),
    }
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
    let table = trash::MountTable::read();
    for path in &work.request.sources {
        work.checkpoint()?;
        work.progress.set_current(name_text(path));
        if work.request.retrying && path.symlink_metadata().is_err() {
            work.progress.add_item();
            continue;
        }
        match trash::usable_place(path, &table) {
            Err(why) => refused_trash(
                work,
                path,
                &why,
                Fingerprint::read(path).ok().map(Removal::Whole),
            ),
            Ok(usable) => {
                let moved = trash::trashed(path, &usable)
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

pub(super) fn refused_trash(work: &Work, path: &Path, why: &Untrashable, removal: Option<Removal>) {
    work.problem(path, why.code(), format!("It can't go to the Trash: {why}"));
    if let (Untrashable::NoTrashHere(_), Some(removal)) = (why, removal) {
        work.undoable(Undoable::Forever {
            path: path.to_path_buf(),
            removal,
        });
    }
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
