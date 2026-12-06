use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::json;

use super::super::files::renaming::{PlannedRename, Refusal, Revision, ShownPlan, ShownPlans};
use super::job::{JobId, JobKind, Phase, ProblemCode, Request};
use super::job_row::Job;
use super::journal::{self, Journal};
use super::renaming;
use super::tests::{self, Scratch, problems};
use super::undo::{UndoPlan, Undoable};
use super::work::{End, Note};
use super::worker;

fn scratch(name: &str) -> Scratch {
    Scratch::new(&format!("rename-{name}"))
}

fn planned(renames: &[(&Path, &str)]) -> Request {
    let sources: Vec<&Path> = renames.iter().map(|(from, _)| *from).collect();
    let mut request = tests::request(JobKind::Rename, &sources, None);
    request.renaming = Some(
        renames
            .iter()
            .map(|(from, to)| PlannedRename {
                from: from.to_path_buf(),
                to: (*to).into(),
            })
            .collect(),
    );
    request
}

fn written(folder: &Path, name: &str, words: &str) -> PathBuf {
    let path = folder.join(name);
    fs::write(&path, words).unwrap();
    path
}

fn read(folder: &Path, name: &str) -> String {
    fs::read_to_string(folder.join(name)).unwrap()
}

fn names(folder: &Path) -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    found.sort();
    found
}

fn undoables(notes: Vec<Note>) -> Vec<Undoable> {
    notes
        .into_iter()
        .filter_map(|note| match note {
            Note::Undoable(item) => Some(item),
            _ => None,
        })
        .collect()
}

fn undone(items: Vec<Undoable>) -> Vec<Note> {
    let plan = UndoPlan {
        undoes: Some(JobKind::Rename),
        items,
    };
    let (work, mut noted, _owner) = tests::work(tests::request(JobKind::Undo, &[], None), None);
    let work = work.for_job(None, Some(Arc::new(plan)));
    worker::run(&work);
    let mut notes = Vec::new();
    while let Ok((_, note)) = noted.try_recv() {
        notes.push(note);
    }
    notes
}

#[test]
fn a_swap_and_a_chain_land_whole_through_a_hidden_name() {
    let root = scratch("swap");
    let a = written(&root, "a", "first");
    let b = written(&root, "b", "second");
    let c = written(&root, "c", "third");
    let d = written(&root, "d", "fourth");

    let notes = tests::run(planned(&[(&a, "b"), (&b, "a"), (&c, "d"), (&d, "e")]), None);

    assert!(problems(&notes).is_empty(), "{notes:?}");
    assert_eq!(tests::ended(&notes), End::Done);
    assert_eq!(names(&root), ["a", "b", "d", "e"]);
    assert_eq!(read(&root, "b"), "first");
    assert_eq!(read(&root, "a"), "second");
    assert_eq!(read(&root, "d"), "third");
    assert_eq!(read(&root, "e"), "fourth");
    assert_eq!(undoables(notes).len(), 4);
}

#[test]
fn a_folder_is_renamed_after_what_is_inside_it() {
    let root = scratch("deepest");
    let album = root.dir("Album");
    let photo = written(&album, "x.jpg", "photo");

    let notes = tests::run(planned(&[(&album, "Trip"), (&photo, "y.jpg")]), None);

    assert!(problems(&notes).is_empty(), "{notes:?}");
    assert_eq!(read(&root.join("Trip"), "y.jpg"), "photo");
    assert!(!album.exists());
}

#[test]
fn a_name_taken_since_the_preview_is_kept_and_the_rest_go_on() {
    let root = scratch("taken");
    let a = written(&root, "a", "ours");
    let b = written(&root, "b", "also ours");
    written(&root, "c", "someone else's");
    let gone = root.join("gone");

    let notes = tests::run(planned(&[(&a, "c"), (&b, "d"), (&gone, "e")]), None);

    assert_eq!(problems(&notes), [ProblemCode::Exists, ProblemCode::Gone]);
    assert_eq!(read(&root, "c"), "someone else's");
    assert_eq!(read(&root, "a"), "ours");
    assert_eq!(read(&root, "d"), "also ours");
}

#[test]
fn undo_puts_a_swap_back_through_the_same_hidden_name() {
    let root = scratch("undo-swap");
    let a = written(&root, "a", "first");
    let b = written(&root, "b", "second");
    let album = root.dir("Album");
    let photo = written(&album, "x.jpg", "photo");
    let notes = tests::run(
        planned(&[(&a, "b"), (&b, "a"), (&album, "Trip"), (&photo, "y.jpg")]),
        None,
    );

    let back = undone(undoables(notes));

    assert!(problems(&back).is_empty(), "{back:?}");
    assert_eq!(names(&root), ["Album", "a", "b"]);
    assert_eq!(read(&root, "a"), "first");
    assert_eq!(read(&root, "b"), "second");
    assert_eq!(read(&album, "x.jpg"), "photo");
}

#[test]
fn undo_leaves_an_item_that_changed_or_whose_old_name_is_taken() {
    let root = scratch("undo-changed");
    let a = written(&root, "a", "ours");
    let c = written(&root, "c", "ours too");
    let notes = tests::run(planned(&[(&a, "b"), (&c, "d")]), None);
    fs::remove_file(root.join("b")).unwrap();
    written(&root, "b", "replaced since");
    written(&root, "c", "made since");

    let back = undone(undoables(notes));

    assert_eq!(problems(&back), [ProblemCode::Exists, ProblemCode::Changed]);
    assert_eq!(read(&root, "b"), "replaced since");
    assert_eq!(read(&root, "c"), "made since");
    assert_eq!(read(&root, "d"), "ours too");
    assert!(!root.join("a").exists());
}

#[test]
fn undo_of_a_swap_leaves_a_changed_partner_where_it_is() {
    let root = scratch("undo-swap-changed");
    let a = written(&root, "a", "first");
    let b = written(&root, "b", "second");
    let notes = tests::run(planned(&[(&a, "b"), (&b, "a")]), None);
    fs::remove_file(root.join("b")).unwrap();
    written(&root, "b", "made since");

    let back = undone(undoables(notes));

    assert_eq!(problems(&back), [ProblemCode::Changed, ProblemCode::Exists]);
    assert_eq!(names(&root), ["a", "b"]);
    assert_eq!(read(&root, "a"), "second");
    assert_eq!(read(&root, "b"), "made since");
}

#[test]
fn a_swap_cut_off_by_a_stop_lands_on_its_new_name_at_the_next_start() {
    let root = scratch("cut-off");
    let journals = root.dir("journals");
    let photos = root.dir("photos");
    let a = written(&photos, "a", "was b");
    written(&photos, ".b.mars-swap-7", "was a");
    let request = planned(&[(&a, "b"), (&photos.join("b"), "a")]);
    let mut journal = Journal::begin(&journals, JobId(7), &request, 1.0).unwrap();
    journal.temp_folder(&photos).unwrap();
    drop(journal);

    let cut = journal::cut_off_jobs(&journals);

    assert_eq!(cut.len(), 1);
    assert_eq!(cut[0].kind, "rename");
    assert_eq!(names(&photos), ["a", "b"]);
    assert_eq!(read(&photos, "b"), "was a");
}

#[test]
fn a_rename_runs_only_the_plan_that_was_shown() {
    let root = scratch("shown");
    let a = written(&root, "a.txt", "a");
    let plans = ShownPlans::default();
    let asked = |revision: Revision| {
        renaming::request(&json!({"preview": "sheet", "revision": revision.0}), &plans)
    };
    let shown = plans.next_revision();
    plans.keep(
        "sheet",
        ShownPlan {
            revision: shown,
            chosen: vec![a.clone()],
            renames: Ok(vec![PlannedRename {
                from: a.clone(),
                to: "Day 01.txt".into(),
            }]),
        },
    );
    let request = asked(shown).unwrap();
    assert_eq!(request.sources, std::slice::from_ref(&a));
    assert_eq!(request.renaming.unwrap()[0].to, "Day 01.txt");
    assert_eq!(
        asked(Revision(shown.0 + 1)).unwrap_err().code,
        "bad_request"
    );

    let refused = plans.next_revision();
    plans.keep(
        "sheet",
        ShownPlan {
            revision: refused,
            chosen: vec![a],
            renames: Err(Refusal::InsideAnArchive),
        },
    );
    assert_eq!(asked(refused).unwrap_err().code, "read_only");
    assert_eq!(asked(shown).unwrap_err().code, "bad_request");
    plans.forget("sheet");
    assert_eq!(asked(refused).unwrap_err().code, "bad_request");
}

#[test]
fn a_failed_rename_job_offers_no_retry() {
    let root = scratch("no-retry");
    let a = written(&root, "a", "a");
    let mut job = Job::new(JobId(1), planned(&[(&a, "b")]), None, 0.0);
    job.phase = Phase::Failed;
    assert!(!job.can_retry());
    assert!(!job.can_continue());
}
