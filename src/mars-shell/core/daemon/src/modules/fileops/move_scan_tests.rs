use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::Arc;

use super::job::JobKind;
use super::mounts::MountKind;
use super::plan::{self, Measure};
use super::progress::Totals;
use super::tests::{Scratch, ended, request, run, work};
use super::tree_copy::Copier;
use super::tree_move::{self, LateWalk};
use super::undo::{UndoPlan, Undoable};
use super::walking::Folder;
use super::work::{End, Note};
use super::worker;

fn project(scratch: &Scratch) -> std::path::PathBuf {
    let source = scratch.dir("from/Project");
    fs::write(source.join("a.txt"), "a").unwrap();
    fs::write(scratch.dir("from/Project/src").join("b.txt"), "bb").unwrap();
    source
}

fn on_another_device(scratch: &Scratch, name: &str) -> Option<Scratch> {
    let other_device = Path::new("/dev/shm");
    let shm = fs::metadata(other_device).ok()?;
    if shm.dev() == fs::metadata(&scratch.0).unwrap().dev() {
        return None;
    }
    Some(Scratch::under(other_device, name))
}

#[test]
fn a_rename_only_move_counts_its_top_item_without_walking_inside() {
    let scratch = Scratch::new("move-scan-rename");
    let source = project(&scratch);
    let into = scratch.dir("to");
    let (work, _noted, _owner) = work(request(JobKind::Move, &[&source], Some(&into)), None);

    let plan = plan::scanned(&work, Some(&Folder::open(&into).unwrap())).unwrap();

    assert_eq!(plan.totals(), Totals { items: 1, bytes: 0 });
    assert_eq!(plan.per_item, [Measure::TopOnly]);
}

#[test]
fn a_rename_only_move_still_finds_clashes_inside_a_merged_folder() {
    let scratch = Scratch::new("move-scan-clash");
    let source = project(&scratch);
    let into = scratch.dir("to");
    fs::write(scratch.dir("to/Project").join("a.txt"), "theirs").unwrap();
    let (work, _noted, _owner) = work(request(JobKind::Move, &[&source], Some(&into)), None);

    let plan = plan::scanned(&work, Some(&Folder::open(&into).unwrap())).unwrap();

    let names: Vec<&str> = plan
        .clashes
        .iter()
        .map(|clash| clash.name.as_str())
        .collect();
    assert_eq!(names, ["Project/a.txt"]);
}

#[test]
fn a_rename_only_move_ends_done_with_everything_moved() {
    let scratch = Scratch::new("move-scan-run");
    let source = project(&scratch);
    let into = scratch.dir("to");

    let notes = run(request(JobKind::Move, &[&source], Some(&into)), None);

    assert_eq!(ended(&notes), End::Done);
    assert!(!source.exists());
    assert_eq!(fs::read(into.join("Project/src/b.txt")).unwrap(), b"bb");
}

#[test]
fn a_move_the_rename_refuses_walks_its_item_and_counts_it_once() {
    let scratch = Scratch::new("move-scan-late");
    let source = project(&scratch);
    let Some(far) = on_another_device(&scratch, "move-scan-late") else {
        return;
    };
    let into = far.dir("to");
    let (work, _noted, _owner) = work(request(JobKind::Move, &[&source], Some(&into)), None);
    work.progress.set_totals(Measure::TopOnly.totals());
    let mut copier = Copier::new(&work, MountKind::Local);
    copier.late_walk = LateWalk::for_item(Measure::TopOnly);

    tree_move::move_item(
        &mut copier,
        &Folder::open(&scratch.0.join("from")).unwrap(),
        OsStr::new("Project"),
        &Folder::open(&into).unwrap(),
    )
    .unwrap();

    assert_eq!(copier.walked_late, Totals { items: 3, bytes: 3 });
    assert_eq!(
        work.progress.snapshot(true).totals,
        Some(Totals { items: 4, bytes: 3 })
    );
    assert!(!source.exists());
    assert_eq!(fs::read(into.join("Project/src/b.txt")).unwrap(), b"bb");
}

#[test]
fn undoing_a_move_across_devices_counts_items_without_walking_them() {
    let scratch = Scratch::new("move-scan-undo");
    let source = project(&scratch);
    let Some(far) = on_another_device(&scratch, "move-scan-undo") else {
        return;
    };
    let into = far.dir("to");
    let items: Vec<Undoable> = run(request(JobKind::Move, &[&source], Some(&into)), None)
        .into_iter()
        .filter_map(|note| match note {
            Note::Undoable(item) => Some(item),
            _ => None,
        })
        .collect();
    let plan = UndoPlan {
        undoes: Some(JobKind::Move),
        items,
    };
    let (work, _noted, _owner) = work(request(JobKind::Undo, &[], None), None);
    let work = work.for_job(None, Some(Arc::new(plan)));

    worker::run(&work);

    assert_eq!(
        work.progress.snapshot(true).totals,
        Some(Totals { items: 1, bytes: 0 })
    );
    assert_eq!(fs::read(source.join("src/b.txt")).unwrap(), b"bb");
    assert!(!into.join("Project").exists());
}
