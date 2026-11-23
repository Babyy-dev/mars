use std::ffi::OsStr;

use rustix::fs::{AtFlags, RenameFlags};
use rustix::io::Errno;

use super::durable::Durable;
use super::job::{ClashAnswer, Halt, ItemError};
use super::placing;
use super::removing;
use super::tree_copy::{Building, Copier, Landing};
use super::undo::Undoable;
use super::walking::{self, Folder, Identity};

pub(super) fn move_item(
    copier: &mut Copier<'_>,
    from: &Folder,
    name: &OsStr,
    into: &Folder,
    answer: Option<ClashAnswer>,
) -> Result<(), Halt> {
    let moved = moved_entry(copier, from, name, into, answer);
    copier.work.noted(&from.path_of(name), moved)
}

fn moved_entry(
    copier: &mut Copier<'_>,
    from: &Folder,
    name: &OsStr,
    into: &Folder,
    answer: Option<ClashAnswer>,
) -> Result<(), ItemError> {
    copier.work.checkpoint()?;
    match rustix::fs::renameat_with(from, name, into, name, RenameFlags::NOREPLACE) {
        Ok(()) => {
            copier.note_landed(into, name, name);
            Ok(())
        }
        Err(Errno::EXIST) => moved_onto_existing(copier, from, name, into, answer),
        Err(Errno::XDEV) => moved_across(copier, from, name, into, answer),
        Err(Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP)
            if copier.target.may_check_then_rename() =>
        {
            if into.stat_of(name).is_ok() {
                return moved_onto_existing(copier, from, name, into, answer);
            }
            rustix::fs::renameat(from, name, into, name)?;
            copier.note_landed(into, name, name);
            Ok(())
        }
        Err(error) => Err(error.into()),
    }
}

fn moved_onto_existing(
    copier: &mut Copier<'_>,
    from: &Folder,
    name: &OsStr,
    into: &Folder,
    answer: Option<ClashAnswer>,
) -> Result<(), ItemError> {
    let ours = from.stat_of(name)?;
    let theirs = into.stat_of(name)?;
    if Identity::of(&ours) == Identity::of(&theirs) {
        return Ok(());
    }
    let ours_is_folder = walking::is_folder(&ours);
    let theirs_is_folder = walking::is_folder(&theirs);
    if ours_is_folder && theirs_is_folder {
        return merged(copier, from, name, into, answer);
    }
    match copier.answers.for_existing(&into.path_of(name)).or(answer) {
        Some(ClashAnswer::Skip) => {
            copier.skips += 1;
            Ok(())
        }
        Some(ClashAnswer::Replace) if !ours_is_folder && !theirs_is_folder => {
            replaced(copier, from, name, into)
        }
        late => kept_both(copier, from, name, into, late),
    }
}

fn merged(
    copier: &mut Copier<'_>,
    from: &Folder,
    name: &OsStr,
    into: &Folder,
    answer: Option<ClashAnswer>,
) -> Result<(), ItemError> {
    let source = from.child(name)?;
    let target = into.child(name)?;
    for child in source.names()? {
        move_item(copier, &source, &child, &target, answer)?;
    }
    match rustix::fs::unlinkat(from, name, AtFlags::REMOVEDIR) {
        Ok(()) | Err(Errno::NOTEMPTY) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn replaced(
    copier: &mut Copier<'_>,
    from: &Folder,
    name: &OsStr,
    into: &Folder,
) -> Result<(), ItemError> {
    match rustix::fs::renameat_with(from, name, into, name, RenameFlags::EXCHANGE) {
        Ok(()) => {
            if let Some(old) = placing::put_away_replaced(from, name, &into.path_of(name))? {
                copier.work.undoable(Undoable::Trashed(old));
            }
            copier.note_landed(into, name, name);
            Ok(())
        }
        Err(Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP) if copier.target.may_rename_over() => {
            rustix::fs::renameat(from, name, into, name)?;
            copier.work.problem(
                &into.path_of(name),
                "replaced_for_good",
                "This place can't keep the old file, so it was replaced for good".into(),
            );
            Ok(())
        }
        Err(error) => Err(error.into()),
    }
}

fn kept_both(
    copier: &mut Copier<'_>,
    from: &Folder,
    name: &OsStr,
    into: &Folder,
    answer: Option<ClashAnswer>,
) -> Result<(), ItemError> {
    let kept = copier.placer.kept_both(from, name, into, name)?;
    copier.note_landed(into, name, &kept);
    if answer.is_none() {
        copier.work.problem(
            &into.path_of(name),
            "kept_both",
            format!(
                "Another file took this name meanwhile; kept both as {}",
                kept.to_string_lossy()
            ),
        );
    }
    Ok(())
}

fn moved_across(
    copier: &mut Copier<'_>,
    from: &Folder,
    name: &OsStr,
    into: &Folder,
    answer: Option<ClashAnswer>,
) -> Result<(), ItemError> {
    let problems = copier.work.problem_count();
    let skips = copier.skips;
    copier.durable = Some(Durable::default());
    let copied = copier.copy_entry(from, name, Landing::new(into, Building::Shared, answer));
    let durable = copier.durable.take().unwrap_or_default();
    copied?;
    if copier.work.problem_count() != problems {
        copier.work.left_in_both(&from.path_of(name));
        return Ok(());
    }
    if copier.skips != skips {
        return Ok(());
    }
    if let Err(error) = durable.finish(into) {
        copier.work.left_in_both(&from.path_of(name));
        return Err(error.into());
    }
    removing::remove_tree(from, name, Some(copier.work))
}
