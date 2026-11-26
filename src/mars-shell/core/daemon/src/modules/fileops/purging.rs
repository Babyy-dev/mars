use std::ffi::OsStr;
use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rustix::io::Errno;

use super::super::files::trash::{self, MountTable};
use super::super::trash::lookup::{self, KnownTrash, TrashRoot};
use super::job::{Halt, ItemError, Phase, ProblemCode};
use super::mounts::FILE_SYSTEM_LIMIT;
use super::progress::Totals;
use super::removing;
use super::trashed::{OpenTrashes, Refusal, TrashFolders, TrashedItem};
use super::work::Work;

const DIRECTORY_SIZES: &str = "directorysizes";
const BEING_WRITTEN: Duration = Duration::from_secs(10);

enum Answer {
    Found(KnownTrash),
    Missing,
    Silent,
}

pub(super) fn purge_all(
    work: &Work,
    known: impl Fn(&Path) -> Option<KnownTrash>,
) -> Result<(), Halt> {
    work.progress.set_totals(Totals {
        items: work.request.trashed.len() as u64,
        bytes: 0,
    });
    work.enter(Phase::Scanning);
    let trashes = OpenTrashes::of_items(work, known)?;
    work.enter(Phase::Running);
    for item in &work.request.trashed {
        work.checkpoint()?;
        work.progress
            .set_current(Some(item.name.to_string_lossy().into_owned()));
        match purged(work, item, &trashes) {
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
    trashes: &OpenTrashes,
) -> Result<Result<(), ItemError>, Refusal> {
    let folders = &trashes.holding(item)?.folders;
    if work.request.retrying && folders.lost(&item.name) {
        return Ok(Ok(()));
    }
    folders.holds(item)?;
    Ok(removed_with_info(work, folders, &item.name))
}

fn removed_with_info(work: &Work, folders: &TrashFolders, name: &OsStr) -> Result<(), ItemError> {
    removing::remove_tree_unlocking(&folders.files, name, work)?;
    folders.drop_info(name)?;
    Ok(())
}

pub(super) fn empty(work: &Work) -> Result<(), Halt> {
    work.enter(Phase::Scanning);
    let table = MountTable::read();
    let roots = match work.request.sources.first() {
        Some(trash) => lookup::root_of(&table, trash).into_iter().collect(),
        None => lookup::in_turn(&table),
    };
    emptied_in_turn(work, roots)
}

pub(super) fn emptied_in_turn(work: &Work, roots: Vec<TrashRoot>) -> Result<(), Halt> {
    let wanted = work.request.sources.first();
    let mut trashes = Vec::new();
    for root in roots {
        work.checkpoint()?;
        let shown = root.shown_path();
        match answer_in_time(root) {
            Answer::Found(trash) if wanted.is_none_or(|wanted| &trash.path == wanted) => {
                trashes.push(trash);
            }
            Answer::Found(_) | Answer::Missing => {}
            Answer::Silent => work.problem(
                &shown,
                ProblemCode::Unavailable,
                "Its drive didn't answer, so its Trash was left as it is".into(),
            ),
        }
    }
    emptied(work, &trashes)
}

fn answer_in_time(root: TrashRoot) -> Answer {
    if !root.takes_nothing_new() {
        return answered(root);
    }
    let (answer, asked) = mpsc::channel();
    thread::spawn(move || answer.send(answered(root)));
    asked
        .recv_timeout(FILE_SYSTEM_LIMIT)
        .unwrap_or(Answer::Silent)
}

fn answered(root: TrashRoot) -> Answer {
    root.found().map_or(Answer::Missing, Answer::Found)
}

pub(super) fn emptied(work: &Work, trashes: &[KnownTrash]) -> Result<(), Halt> {
    work.enter(Phase::Running);
    let started = SystemTime::now();
    let mut items = 0;
    for trash in trashes {
        work.checkpoint()?;
        let listed = TrashFolders::of(trash).and_then(|found| {
            let names = found.files.names().map_err(Refusal::of)?;
            Ok((found, names))
        });
        let (found, names) = match listed {
            Ok(listed) => listed,
            Err(refusal) => {
                work.problem(&trash.path, refusal.code, refusal.msg);
                continue;
            }
        };
        items += names.len() as u64;
        work.progress.set_totals(Totals { items, bytes: 0 });
        for name in &names {
            work.checkpoint()?;
            work.progress
                .set_current(Some(name.to_string_lossy().into_owned()));
            let removed = removed_with_info(work, &found, name);
            work.noted(&found.files.path_of(name), removed)?;
            work.progress.add_item();
        }
        let swept = left_info_swept(&found, started).and_then(|()| sizes_dropped(&trash.path));
        work.noted(&trash.path, swept.map_err(ItemError::from))?;
    }
    Ok(())
}

fn left_info_swept(folders: &TrashFolders, started: SystemTime) -> Result<(), Errno> {
    let settled = started
        .checked_sub(BEING_WRITTEN)
        .and_then(|settled| settled.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |settled| settled.as_secs());
    for info_name in folders.info.names()? {
        let Some(name) = trash::trash_name_of_info(&info_name) else {
            continue;
        };
        let written_before = folders
            .info
            .stat_of(&info_name)
            .is_ok_and(|info| u64::try_from(info.st_mtime).is_ok_and(|at| at < settled));
        if written_before && folders.lost(name) {
            folders.drop_info(name)?;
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
