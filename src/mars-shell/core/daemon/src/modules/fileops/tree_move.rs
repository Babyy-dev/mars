use std::ffi::OsStr;

use rustix::fs::{AtFlags, RenameFlags};
use rustix::io::Errno;

use super::copied::{Copied, Leftover, Source};
use super::durable::Durable;
use super::job::{ClashAnswer, Halt, ItemError};
use super::placing::{Swapped, Way};
use super::tree_copy::{Building, Copier, Landing};
use super::undo::Undoable;
use super::walking::{self, Folder, Identity};

pub(super) fn move_item(
    copier: &mut Copier<'_>,
    from: &Folder,
    name: &OsStr,
    into: &Folder,
) -> Result<(), Halt> {
    let moved = moved_entry(copier, from, name, into);
    copier.work.noted(&from.path_of(name), moved)
}

fn moved_entry(
    copier: &mut Copier<'_>,
    from: &Folder,
    name: &OsStr,
    into: &Folder,
) -> Result<(), ItemError> {
    copier.work.checkpoint()?;
    match rustix::fs::renameat_with(from, name, into, name, RenameFlags::NOREPLACE) {
        Ok(()) => {
            copier.note_landed(into, name, name);
            Ok(())
        }
        Err(Errno::EXIST) => moved_onto_existing(copier, from, name, into),
        Err(Errno::XDEV) => moved_across(copier, from, name, into),
        Err(Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP)
            if copier.target.may_check_then_rename() =>
        {
            if into.stat_of(name).is_ok() {
                return moved_onto_existing(copier, from, name, into);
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
) -> Result<(), ItemError> {
    let ours = from.stat_of(name)?;
    let theirs = into.stat_of(name)?;
    if Identity::of(&ours) == Identity::of(&theirs) {
        return Ok(());
    }
    let ours_is_folder = walking::is_folder(&ours);
    let theirs_is_folder = walking::is_folder(&theirs);
    if ours_is_folder && theirs_is_folder {
        return merged(copier, from, name, into);
    }
    match copier.answers.for_existing(&into.path_of(name)) {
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
) -> Result<(), ItemError> {
    let source = from.child(name)?;
    let target = into.child(name)?;
    for child in source.names()? {
        move_item(copier, &source, &child, &target)?;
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
    let way = Way {
        from,
        name,
        into,
        target: name,
    };
    match copier.placer.replaced_by(copier.work, way)? {
        Swapped::Trashed(old) => copier.work.undoable(Undoable::Trashed(old)),
        Swapped::InPlace => {}
        Swapped::NotReplaced => {
            copier.skips += 1;
            return Ok(());
        }
    }
    copier.note_landed(into, name, name);
    Ok(())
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
) -> Result<(), ItemError> {
    let placed_before = copier.landed.len();
    copier.durable = Some(Durable::default());
    let matched = copier
        .work
        .with_mount_table(|table| Source::on(table, from.path()));
    let source = from.path_of(name);
    let scanned_entries = std::mem::take(&mut copier.scanned_entries);
    copier.copied = Some(Copied::new(matched, &source, scanned_entries));
    let copying = copier.copy_entry(from, name, Landing::new(into, Building::Shared, None));
    let durable = copier.durable.take().unwrap_or_default();
    let copied = copier
        .copied
        .take()
        .expect("the record set above lasts through the copy");
    copying?;
    if let Err(error) = durable.finish(into) {
        copier.work.left_in_both(&source);
        return Err(error.into());
    }
    let leftover = copied
        .remove_from(from, name, copier.work)
        .inspect_err(|_| copier.work.left_in_both(&source))?;
    let placed_but_kept = leftover == Leftover::Untouched && copier.landed.len() != placed_before;
    if leftover == Leftover::Stayed || placed_but_kept {
        copier.work.left_in_both(&source);
    }
    Ok(())
}
