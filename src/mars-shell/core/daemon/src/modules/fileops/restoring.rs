use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use rustix::fs::{AtFlags, Mode, RenameFlags};
use rustix::io::Errno;

use super::super::trash::lookup::KnownTrash;
use super::clash_list::{Answers, Clash};
use super::job::{ClashAnswer, Halt, ItemError, Phase};
use super::mounts::MountKind;
use super::placing;
use super::plan;
use super::progress::Totals;
use super::removing;
use super::trashed::{Opened, Refusal, TrashedItem};
use super::tree_copy::{Building, Copier, Landing};
use super::tree_move;
use super::walking::{self, Folder};
use super::work::Work;

const STAGING_FOLDER: u32 = 0o700;

struct Restorable<'item> {
    item: &'item TrashedItem,
    opened: Opened,
    original: PathBuf,
}

impl Restorable<'_> {
    fn name(&self) -> &OsStr {
        &self.item.name
    }

    fn target_name(&self) -> &OsStr {
        self.original.file_name().unwrap_or(self.name())
    }

    fn target_folder(&self) -> &Path {
        self.original.parent().unwrap_or(Path::new("/"))
    }
}

pub(super) fn restore_all(
    work: &Work,
    known: impl Fn(&Path) -> Option<KnownTrash>,
) -> Result<(), Halt> {
    work.enter(Phase::Scanning);
    let mut ready = Vec::new();
    let mut clashes = Vec::new();
    for item in &work.request.trashed {
        work.checkpoint()?;
        match restorable(work, item, &known) {
            Ok(None) => {}
            Ok(Some(found)) => {
                clashes.extend(clashes_of(work, &found)?);
                ready.push(found);
            }
            Err(refusal) => work.problem(&item.path(), refusal.code, refusal.msg),
        }
    }
    work.progress.set_totals(Totals {
        items: ready.len() as u64,
        bytes: 0,
    });
    let answers = match work.request.on_clash {
        None if !clashes.is_empty() => work.answer_to(&clashes)?,
        answer => Answers::all(answer),
    };
    work.enter(Phase::Running);
    for (done, found) in ready.iter().enumerate() {
        work.checkpoint()?;
        work.progress
            .set_current(Some(found.target_name().to_string_lossy().into_owned()));
        restore_one(work, found, &answers)?;
        work.progress.settle(Totals {
            items: done as u64 + 1,
            bytes: 0,
        });
    }
    Ok(())
}

fn restorable<'item>(
    work: &Work,
    item: &'item TrashedItem,
    known: &impl Fn(&Path) -> Option<KnownTrash>,
) -> Result<Option<Restorable<'item>>, Refusal> {
    let trash = known(&item.trash).ok_or_else(Refusal::gone)?;
    let opened = Opened::of(&trash)?;
    if work.request.retrying && opened.lost(&item.name) {
        return Ok(None);
    }
    opened.holds(item)?;
    let original = trash.original_of(&item.name).ok_or_else(|| Refusal {
        code: "no_original",
        msg: "Where it came from isn't known; restore it to a folder of your choice".into(),
    })?;
    Ok(Some(Restorable {
        item,
        opened,
        original,
    }))
}

fn clashes_of(work: &Work, found: &Restorable<'_>) -> Result<Vec<Clash>, Halt> {
    let Ok(into) = Folder::open(found.target_folder()) else {
        return Ok(Vec::new());
    };
    plan::clashes_on_return(
        work,
        &found.opened.files,
        found.name(),
        &into,
        found.target_name(),
    )
}

fn restore_one(work: &Work, found: &Restorable<'_>, answers: &Answers) -> Result<(), Halt> {
    if let Err(refusal) = found.opened.holds(found.item) {
        work.problem(&found.item.path(), refusal.code, refusal.msg);
        return Ok(());
    }
    let folder = found.target_folder();
    let into = fs::create_dir_all(folder)
        .map_err(ItemError::from)
        .and_then(|()| Folder::open(folder).map_err(ItemError::from));
    let into = match into {
        Ok(into) => into,
        Err(error) => return work.noted(&found.original, Err(error)),
    };
    let mut copier = Copier::new(work, MountKind::of(folder));
    copier.answers = answers.clone();
    let back = Return {
        from: &found.opened.files,
        name: found.name(),
        into: &into,
        target: found.target_name(),
    };
    let placed = placed(&mut copier, back, answers.default);
    if placed.is_err() {
        let cleaned = copier.placer.clean_up();
        work.noted(&found.original, cleaned)?;
    }
    work.noted(&found.original, placed)?;
    if !found.opened.lost(found.name()) {
        return Ok(());
    }
    let forgotten = found
        .opened
        .drop_info(found.name())
        .map_err(ItemError::from);
    work.noted(&found.item.path(), forgotten)
}

#[derive(Clone, Copy)]
struct Return<'way> {
    from: &'way Folder,
    name: &'way OsStr,
    into: &'way Folder,
    target: &'way OsStr,
}

fn placed(
    copier: &mut Copier<'_>,
    back: Return<'_>,
    answer: Option<ClashAnswer>,
) -> Result<(), ItemError> {
    copier.work.checkpoint()?;
    match copier
        .placer
        .renamed(back.from, back.name, back.into, back.target)
    {
        Ok(()) => Ok(()),
        Err(Errno::EXIST) => onto_existing(copier, back, answer),
        Err(Errno::XDEV) => across(copier, back, answer),
        Err(error) => Err(error.into()),
    }
}

fn onto_existing(
    copier: &mut Copier<'_>,
    back: Return<'_>,
    answer: Option<ClashAnswer>,
) -> Result<(), ItemError> {
    let Return {
        from,
        name,
        into,
        target,
    } = back;
    let ours_is_folder = walking::is_folder(&from.stat_of(name)?);
    let theirs_is_folder = walking::is_folder(&into.stat_of(target)?);
    if ours_is_folder && theirs_is_folder {
        return merged(copier, from, name, &into.child(target)?, answer);
    }
    let answer = copier
        .answers
        .for_existing(&into.path_of(target))
        .or(answer);
    match answer {
        Some(ClashAnswer::Skip) => {
            copier.skips += 1;
            Ok(())
        }
        Some(ClashAnswer::Replace) if !ours_is_folder && !theirs_is_folder => {
            rustix::fs::renameat_with(from, name, into, target, RenameFlags::EXCHANGE)?;
            placing::put_away_replaced(from, name, &into.path_of(target)).map(|_| ())
        }
        _ => {
            let kept = copier.placer.kept_both(from, name, into, target)?;
            if answer.is_none() {
                copier.work.problem(
                    &into.path_of(target),
                    "kept_both",
                    format!(
                        "Another file took this name meanwhile; kept both as {}",
                        kept.to_string_lossy()
                    ),
                );
            }
            Ok(())
        }
    }
}

fn merged(
    copier: &mut Copier<'_>,
    from: &Folder,
    name: &OsStr,
    target: &Folder,
    answer: Option<ClashAnswer>,
) -> Result<(), ItemError> {
    let source = from.child(name)?;
    for child in source.names()? {
        tree_move::move_item(copier, &source, &child, target, answer)?;
    }
    match rustix::fs::unlinkat(from, name, AtFlags::REMOVEDIR) {
        Ok(()) | Err(Errno::NOTEMPTY) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn across(
    copier: &mut Copier<'_>,
    back: Return<'_>,
    answer: Option<ClashAnswer>,
) -> Result<(), ItemError> {
    let Return {
        from, name, into, ..
    } = back;
    let work = copier.work;
    let staging_name = copier.placer.temp_name(back.target);
    rustix::fs::mkdirat(into, &staging_name, Mode::from_raw_mode(STAGING_FOLDER))?;
    copier.placer.track(into, &staging_name);
    let staging = into.child(&staging_name)?;
    let problems = work.problem_count();
    copier.copy_entry(from, name, Landing::new(&staging, Building::Fresh, None))?;
    if work.problem_count() != problems {
        work.left_in_both(&from.path_of(name));
        return removing::remove_tree(into, &staging_name, None);
    }
    let skips = copier.skips;
    placed(
        copier,
        Return {
            from: &staging,
            ..back
        },
        answer,
    )?;
    removing::remove_tree(into, &staging_name, None)?;
    if copier.skips != skips {
        return Ok(());
    }
    if let Err(error) = rustix::fs::syncfs(into) {
        work.left_in_both(&from.path_of(name));
        return Err(error.into());
    }
    removing::remove_tree(from, name, Some(work))
}
