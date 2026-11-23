use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};

use serde_json::json;

use super::super::files::trash;
use super::commands;
use super::job::{ClashAnswer, JobId, JobKind, Request};
use super::undo::{Fingerprint, UndoPlan, Undoable};
use super::work::{Controls, Note, Work};
use super::worker;
use crate::util::jobs::{PauseGate, StopOnDrop};

fn scratch(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("mars-undo-{}-{name}", std::process::id()));
    fs::remove_dir_all(&root).ok();
    fs::create_dir_all(&root).unwrap();
    root
}

fn run(request: Request, plan: Option<UndoPlan>) -> Vec<Note> {
    let (notes, mut noted) = tokio::sync::mpsc::unbounded_channel();
    let (_answers, answered) = mpsc::channel();
    let owner = StopOnDrop::default();
    let mut work = Work::new(
        JobId(1),
        request,
        Arc::default(),
        Controls {
            stop: owner.flag(),
            pause: PauseGate::default(),
            answers: answered,
            notes,
        },
    );
    if let Some(plan) = plan {
        work = work.undoing(Arc::new(plan));
    }
    worker::run(&work);
    let mut found = Vec::new();
    while let Ok((_, note)) = noted.try_recv() {
        found.push(note);
    }
    found
}

fn request(kind: JobKind, sources: Vec<PathBuf>, into: Option<&Path>) -> Request {
    Request {
        kind,
        sources,
        into: into.map(Path::to_path_buf),
        window: None,
        on_clash: None,
        retrying: false,
        trashed: Vec::new(),
        permissions: None,
        edits: Vec::new(),
    }
}

fn undoable(notes: Vec<Note>) -> Vec<Undoable> {
    notes
        .into_iter()
        .filter_map(|note| match note {
            Note::Undoable(item) => Some(item),
            _ => None,
        })
        .collect()
}

fn problems(notes: &[Note]) -> Vec<(&'static str, PathBuf)> {
    notes
        .iter()
        .filter_map(|note| match note {
            Note::Problem(problem) => Some((problem.code, problem.path.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn a_move_goes_back_except_the_item_that_was_swapped_since() {
    let root = scratch("move");
    let (from, into) = (root.join("from"), root.join("into"));
    fs::create_dir_all(from.join("folder")).unwrap();
    fs::create_dir_all(&into).unwrap();
    fs::write(from.join("a"), "a").unwrap();
    fs::write(from.join("folder/inside"), "x").unwrap();
    let sources = vec![from.join("a"), from.join("folder")];
    let items = undoable(run(request(JobKind::Move, sources, Some(&into)), None));
    assert_eq!(items.len(), 2);
    fs::remove_file(into.join("a")).unwrap();
    fs::write(into.join("a"), "someone else's").unwrap();

    let plan = UndoPlan {
        undoes: Some(JobKind::Move),
        items,
    };
    let notes = run(request(JobKind::Undo, Vec::new(), None), Some(plan));

    assert_eq!(problems(&notes), vec![("changed", into.join("a"))]);
    assert_eq!(fs::read(from.join("folder/inside")).unwrap(), b"x");
    assert!(!into.join("folder").exists());
    assert_eq!(fs::read(into.join("a")).unwrap(), b"someone else's");
    assert!(!from.join("a").exists());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn a_move_back_never_replaces_what_took_the_old_name() {
    let root = scratch("taken");
    let (from, into) = (root.join("from"), root.join("into"));
    fs::create_dir_all(&from).unwrap();
    fs::create_dir_all(&into).unwrap();
    fs::write(from.join("a"), "ours").unwrap();
    let items = undoable(run(
        request(JobKind::Move, vec![from.join("a")], Some(&into)),
        None,
    ));
    fs::write(from.join("a"), "new").unwrap();

    let plan = UndoPlan {
        undoes: Some(JobKind::Move),
        items,
    };
    let notes = run(request(JobKind::Undo, Vec::new(), None), Some(plan));

    assert_eq!(problems(&notes), vec![("exists", from.join("a"))]);
    assert_eq!(fs::read(from.join("a")).unwrap(), b"new");
    assert_eq!(fs::read(into.join("a")).unwrap(), b"ours");
    fs::remove_dir_all(&root).ok();
}

#[test]
fn an_edited_copy_is_left_where_it_is() {
    let root = scratch("copy");
    let (from, into) = (root.join("from"), root.join("into"));
    fs::create_dir_all(&from).unwrap();
    fs::create_dir_all(into.join("merged")).unwrap();
    fs::create_dir_all(from.join("merged")).unwrap();
    fs::write(from.join("merged/new.txt"), "copy me").unwrap();
    let items = undoable(run(
        request(JobKind::Copy, vec![from.join("merged")], Some(&into)),
        None,
    ));
    let paths: Vec<_> = items
        .iter()
        .map(|item| item.shown_path().to_path_buf())
        .collect();
    assert_eq!(paths, vec![into.join("merged/new.txt")]);
    assert_eq!(items[0].returns_to(), from.join("merged/new.txt"));
    fs::write(into.join("merged/new.txt"), "edited since").unwrap();

    let plan = UndoPlan {
        undoes: Some(JobKind::Copy),
        items,
    };
    let notes = run(request(JobKind::Undo, Vec::new(), None), Some(plan));

    assert_eq!(
        problems(&notes),
        vec![("changed", into.join("merged/new.txt"))]
    );
    assert_eq!(
        fs::read(into.join("merged/new.txt")).unwrap(),
        b"edited since"
    );
    fs::remove_dir_all(&root).ok();
}

fn mode_of(path: &Path) -> u32 {
    fs::symlink_metadata(path).unwrap().permissions().mode() & 0o7777
}

#[test]
fn a_folders_modes_change_as_a_job_and_go_back_except_what_was_replaced() {
    let root = scratch("modes");
    let target = root.join("target");
    fs::create_dir_all(target.join("sub")).unwrap();
    for leaf in ["sub/leaf", "kept", "swapped"] {
        fs::write(target.join(leaf), "x").unwrap();
        fs::set_permissions(target.join(leaf), fs::Permissions::from_mode(0o644)).unwrap();
    }
    symlink("/", target.join("sub/jump")).unwrap();
    let args = json!({
        "paths": [target],
        "recursive": {"files_mode": "0600", "folders_mode": "0710"},
    });
    let changing = commands::request(JobKind::Permissions, &args).unwrap();
    let notes = run(changing, None);
    assert!(problems(&notes).is_empty());
    assert_eq!(mode_of(&target.join("sub/leaf")), 0o600);
    assert_eq!(mode_of(&target.join("sub")), 0o700);
    assert_eq!(mode_of(&target), 0o700);
    let items = undoable(notes);
    assert_eq!(items.len(), 5);
    assert_eq!(items[0].shown_path(), target);

    fs::write(root.join("new"), "someone else's").unwrap();
    fs::set_permissions(root.join("new"), fs::Permissions::from_mode(0o600)).unwrap();
    fs::rename(root.join("new"), target.join("swapped")).unwrap();
    let plan = UndoPlan {
        undoes: Some(JobKind::Permissions),
        items,
    };
    let notes = run(request(JobKind::Undo, Vec::new(), None), Some(plan));

    assert_eq!(problems(&notes), vec![("changed", target.join("swapped"))]);
    assert_eq!(mode_of(&target.join("sub/leaf")), 0o644);
    assert_eq!(mode_of(&target.join("kept")), 0o644);
    assert_eq!(mode_of(&target.join("swapped")), 0o600);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn one_item_alone_is_a_props_change_not_a_job() {
    let refused = commands::request(
        JobKind::Permissions,
        &json!({"paths": ["/a"], "mode": "0644"}),
    )
    .unwrap_err();
    assert_eq!(refused.code, "bad_request");
}

pub(super) fn forget_trashed_from(root: &Path) {
    let place = trash::place_for(root, &trash::mount_table());
    let Some(trash) = trash::trash_folder_if_present(&place) else {
        return;
    };
    for entry in fs::read_dir(trash.join("info"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let info = entry.path();
        let marker = root.file_name().unwrap().to_str().unwrap();
        let ours = fs::read_to_string(&info).is_ok_and(|text| text.contains(marker));
        if ours {
            let name = info.file_stem().unwrap().to_owned();
            let kept = trash.join("files").join(&name);
            fs::remove_dir_all(&kept)
                .or_else(|_| fs::remove_file(&kept))
                .ok();
            fs::remove_file(&info).ok();
        }
    }
}

fn replacing(kind: JobKind, from: &Path, into: &Path) -> Request {
    Request {
        on_clash: Some(ClashAnswer::Replace),
        ..request(kind, vec![from.to_path_buf()], Some(into))
    }
}

fn undo_of(undoes: Option<JobKind>, items: Vec<Undoable>) -> Vec<Note> {
    let plan = UndoPlan { undoes, items };
    run(request(JobKind::Undo, Vec::new(), None), Some(plan))
}

#[test]
fn a_replaced_file_comes_back_from_the_trash_when_a_copy_is_undone() {
    let root = scratch("replaced-copy");
    let (from, into) = (root.join("from"), root.join("into"));
    fs::create_dir_all(&from).unwrap();
    fs::create_dir_all(&into).unwrap();
    fs::write(from.join("a"), "new").unwrap();
    fs::write(into.join("a"), "old").unwrap();
    let notes = run(replacing(JobKind::Copy, &from.join("a"), &into), None);
    assert!(problems(&notes).is_empty());
    assert_eq!(fs::read(into.join("a")).unwrap(), b"new");
    let items = undoable(notes);
    assert_eq!(items.len(), 2);

    let notes = undo_of(Some(JobKind::Copy), items);

    assert!(problems(&notes).is_empty());
    assert_eq!(fs::read(into.join("a")).unwrap(), b"old");
    assert_eq!(fs::read(from.join("a")).unwrap(), b"new");
    forget_trashed_from(&root);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn a_replaced_file_comes_back_when_a_move_is_undone() {
    let root = scratch("replaced-move");
    let (from, into) = (root.join("from"), root.join("into"));
    fs::create_dir_all(&from).unwrap();
    fs::create_dir_all(&into).unwrap();
    fs::write(from.join("a"), "new").unwrap();
    fs::write(into.join("a"), "old").unwrap();
    let items = undoable(run(replacing(JobKind::Move, &from.join("a"), &into), None));
    assert_eq!(fs::read(into.join("a")).unwrap(), b"new");

    let notes = undo_of(Some(JobKind::Move), items);

    assert!(problems(&notes).is_empty());
    assert_eq!(fs::read(into.join("a")).unwrap(), b"old");
    assert_eq!(fs::read(from.join("a")).unwrap(), b"new");
    forget_trashed_from(&root);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn an_edited_replacement_stays_and_the_replaced_file_stays_in_the_trash() {
    let root = scratch("replaced-edited");
    let (from, into) = (root.join("from"), root.join("into"));
    fs::create_dir_all(&from).unwrap();
    fs::create_dir_all(&into).unwrap();
    fs::write(from.join("a"), "new").unwrap();
    fs::write(into.join("a"), "old").unwrap();
    let items = undoable(run(replacing(JobKind::Copy, &from.join("a"), &into), None));
    fs::write(into.join("a"), "edited since").unwrap();

    let notes = undo_of(Some(JobKind::Copy), items);

    assert_eq!(
        problems(&notes),
        vec![("changed", into.join("a")), ("exists", into.join("a"))]
    );
    assert_eq!(fs::read(into.join("a")).unwrap(), b"edited since");
    forget_trashed_from(&root);
    fs::remove_dir_all(&root).ok();
}

fn made(
    command: fn(&serde_json::Value) -> Result<commands::Made, crate::mailbox::CmdError>,
    args: &serde_json::Value,
) -> Vec<Undoable> {
    command(args).unwrap().item.into_iter().collect()
}

#[test]
fn a_new_folder_is_removed_while_empty_and_the_same_one() {
    let root = scratch("new-folder");
    let items = made(
        commands::new_folder,
        &json!({"folder": root, "name": "fresh"}),
    );
    assert_eq!(items.len(), 1);
    let notes = undo_of(None, items);
    assert!(problems(&notes).is_empty());
    assert!(!root.join("fresh").exists());

    let items = made(
        commands::new_folder,
        &json!({"folder": root, "name": "filled"}),
    );
    fs::write(root.join("filled/inside"), "x").unwrap();
    let notes = undo_of(None, items);
    assert_eq!(problems(&notes), vec![("changed", root.join("filled"))]);
    assert!(root.join("filled/inside").exists());

    let items = made(
        commands::new_folder,
        &json!({"folder": root, "name": "swapped"}),
    );
    fs::remove_dir(root.join("swapped")).unwrap();
    fs::create_dir(root.join("swapped")).unwrap();
    let notes = undo_of(None, items);
    assert_eq!(problems(&notes), vec![("changed", root.join("swapped"))]);
    assert!(root.join("swapped").is_dir());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn a_new_file_goes_to_the_trash_only_while_unchanged() {
    let root = scratch("new-file");
    let items = made(
        commands::new_file,
        &json!({"folder": root, "name": "fresh.txt"}),
    );
    assert_eq!(items.len(), 1);
    let notes = undo_of(None, items);
    assert!(problems(&notes).is_empty());
    assert!(!root.join("fresh.txt").exists());

    let items = made(
        commands::new_file,
        &json!({"folder": root, "name": "typed.txt"}),
    );
    fs::write(root.join("typed.txt"), "typed").unwrap();
    let notes = undo_of(None, items);
    assert_eq!(problems(&notes), vec![("changed", root.join("typed.txt"))]);
    assert_eq!(fs::read(root.join("typed.txt")).unwrap(), b"typed");
    forget_trashed_from(&root);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn deleting_for_good_checks_the_print_and_never_follows_links() {
    let root = scratch("forever");
    let outside = root.join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("keep"), "keep").unwrap();
    let doomed = root.join("doomed");
    fs::create_dir_all(doomed.join("deep")).unwrap();
    fs::write(doomed.join("deep/file"), "x").unwrap();
    symlink(&outside, doomed.join("deep/link")).unwrap();
    let edited = root.join("edited");
    fs::write(&edited, "one").unwrap();
    let items = vec![
        Undoable::Forever {
            print: Fingerprint::read(&doomed).unwrap(),
            path: doomed.clone(),
        },
        Undoable::Forever {
            print: Fingerprint::read(&edited).unwrap(),
            path: edited.clone(),
        },
    ];
    fs::write(&edited, "two, longer").unwrap();

    let notes = undo_of(Some(JobKind::Undo), items);

    assert_eq!(problems(&notes), vec![("changed", edited.clone())]);
    assert!(!doomed.exists());
    assert_eq!(fs::read(outside.join("keep")).unwrap(), b"keep");
    assert_eq!(fs::read(&edited).unwrap(), b"two, longer");
    assert!(undoable(notes).is_empty());
    fs::remove_dir_all(&root).ok();
}
