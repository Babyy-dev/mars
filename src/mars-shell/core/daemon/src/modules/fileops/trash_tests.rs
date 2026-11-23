use std::fs;
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::{Path, PathBuf};
use std::time::Instant;

use super::super::trash::lookup::KnownTrash;
use super::job::{Answer, ClashAnswer, JobId, JobKind, Request};
use super::job_row::Job;
use super::purging;
use super::restoring;
use super::tests::{Scratch, problems, work};
use super::trashed::TrashedItem;
use super::walking::Identity;
use super::work::Note;

struct Drive {
    top: PathBuf,
    trash: PathBuf,
}

impl Drive {
    fn new(scratch: &Scratch, name: &str) -> Drive {
        let top = scratch.dir(name);
        let trash = top.join(".Trash-test");
        fs::create_dir_all(trash.join("files")).unwrap();
        fs::create_dir_all(trash.join("info")).unwrap();
        Drive { top, trash }
    }

    fn known(&self) -> KnownTrash {
        KnownTrash::on_drive(&self.top, &self.trash)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.trash.join("files").join(name)
    }

    fn info(&self, name: &str) -> PathBuf {
        self.trash.join("info").join(format!("{name}.trashinfo"))
    }

    fn trashed(&self, name: &str, original: &str) -> TrashedItem {
        fs::write(
            self.info(name),
            format!("[Trash Info]\nPath={original}\nDeletionDate=2026-11-22T10:00:00\n"),
        )
        .unwrap();
        self.item(name)
    }

    fn item(&self, name: &str) -> TrashedItem {
        let stat = fs::symlink_metadata(self.file(name)).unwrap();
        TrashedItem {
            trash: self.trash.clone(),
            name: name.into(),
            identity: Identity {
                device: stat.dev(),
                inode: stat.ino(),
            },
        }
    }

    fn listing(&self) -> Vec<String> {
        let mut names: Vec<String> = ["files", "info"]
            .iter()
            .flat_map(|part| fs::read_dir(self.trash.join(part)).unwrap())
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

fn request(kind: JobKind, trashed: Vec<TrashedItem>) -> Request {
    Request {
        kind,
        sources: trashed.iter().map(TrashedItem::path).collect(),
        into: None,
        window: None,
        on_clash: None,
        retrying: false,
        trashed,
        permissions: None,
        edits: Vec::new(),
    }
}

fn restored(drive: &Drive, request: Request, answer: Option<Answer>) -> Vec<Note> {
    let (work, mut noted, _owner) = work(request, answer);
    restoring::restore_all(&work, |_: &Path| Some(drive.known())).unwrap();
    notes(&mut noted)
}

fn notes(noted: &mut tokio::sync::mpsc::UnboundedReceiver<(JobId, Note)>) -> Vec<Note> {
    let mut notes = Vec::new();
    while let Ok((_, note)) = noted.try_recv() {
        notes.push(note);
    }
    notes
}

#[test]
fn each_restored_clash_follows_its_own_answer() {
    let scratch = Scratch::new("restore-each");
    let drive = Drive::new(&scratch, "stick");
    fs::write(drive.top.join("x.txt"), "x newer").unwrap();
    fs::write(drive.top.join("y.txt"), "y newer").unwrap();
    fs::write(drive.file("x.txt"), "x older").unwrap();
    fs::write(drive.file("y.txt"), "y older").unwrap();
    let items = vec![
        drive.trashed("x.txt", "x.txt"),
        drive.trashed("y.txt", "y.txt"),
    ];

    let notes = restored(
        &drive,
        request(JobKind::Restore, items),
        Some(Answer::Each(vec![ClashAnswer::KeepBoth, ClashAnswer::Skip])),
    );

    assert!(
        notes
            .iter()
            .any(|note| matches!(note, Note::Asking { clashes: 2, .. }))
    );
    assert_eq!(
        fs::read_to_string(drive.top.join("x 2.txt")).unwrap(),
        "x older"
    );
    assert_eq!(
        fs::read_to_string(drive.top.join("y.txt")).unwrap(),
        "y newer"
    );
    assert!(!drive.top.join("y 2.txt").exists());
    assert_eq!(drive.listing(), ["y.txt", "y.txt.trashinfo"]);
}

#[test]
fn a_restore_makes_the_missing_folder_again_and_forgets_the_info() {
    let scratch = Scratch::new("restore-parent");
    let drive = Drive::new(&scratch, "stick");
    fs::write(drive.file("a.txt"), "hello").unwrap();
    let item = drive.trashed("a.txt", "docs/deep/a.txt");

    let notes = restored(&drive, request(JobKind::Restore, vec![item]), None);

    assert!(problems(&notes).is_empty(), "{notes:?}");
    assert_eq!(
        fs::read_to_string(drive.top.join("docs/deep/a.txt")).unwrap(),
        "hello"
    );
    assert!(drive.listing().is_empty());
}

#[test]
fn a_restore_onto_a_taken_name_asks_once_and_keeps_both() {
    let scratch = Scratch::new("restore-clash");
    let drive = Drive::new(&scratch, "stick");
    fs::write(drive.top.join("a.txt"), "newer").unwrap();
    fs::write(drive.file("a.txt.2"), "older").unwrap();
    let item = drive.trashed("a.txt.2", "a.txt");

    let notes = restored(
        &drive,
        request(JobKind::Restore, vec![item]),
        Some(Answer::All(ClashAnswer::KeepBoth)),
    );

    assert!(
        notes
            .iter()
            .any(|note| matches!(note, Note::Asking { clashes: 1, .. }))
    );
    assert_eq!(
        fs::read_to_string(drive.top.join("a.txt")).unwrap(),
        "newer"
    );
    assert_eq!(
        fs::read_to_string(drive.top.join("a 2.txt")).unwrap(),
        "older"
    );
    assert!(drive.listing().is_empty());
}

#[test]
fn a_restored_folder_merges_into_the_folder_already_there() {
    let scratch = Scratch::new("restore-merge");
    let drive = Drive::new(&scratch, "stick");
    fs::create_dir_all(drive.top.join("Photos")).unwrap();
    fs::write(drive.top.join("Photos/kept.jpg"), "k").unwrap();
    fs::create_dir_all(drive.file("Photos")).unwrap();
    fs::write(drive.file("Photos/back.jpg"), "b").unwrap();
    let item = drive.trashed("Photos", "Photos");

    let notes = restored(&drive, request(JobKind::Restore, vec![item]), None);

    assert!(problems(&notes).is_empty(), "{notes:?}");
    assert!(drive.top.join("Photos/kept.jpg").exists());
    assert!(drive.top.join("Photos/back.jpg").exists());
    assert!(drive.listing().is_empty());
}

#[test]
fn an_item_replaced_since_the_row_was_read_is_left_alone() {
    let scratch = Scratch::new("restore-changed");
    let drive = Drive::new(&scratch, "stick");
    fs::write(drive.file("a.txt"), "someone else's").unwrap();
    let mut item = drive.trashed("a.txt", "a.txt");
    item.identity.inode += 1;

    let notes = restored(&drive, request(JobKind::Restore, vec![item]), None);

    assert_eq!(problems(&notes), ["changed"]);
    assert!(!drive.top.join("a.txt").exists());
    assert_eq!(drive.listing(), ["a.txt", "a.txt.trashinfo"]);
}

#[test]
fn an_item_without_info_is_refused_as_having_no_original() {
    let scratch = Scratch::new("restore-orphan");
    let drive = Drive::new(&scratch, "stick");
    fs::write(drive.file("orphan"), "x").unwrap();
    let item = drive.item("orphan");

    let notes = restored(&drive, request(JobKind::Restore, vec![item]), None);

    assert_eq!(problems(&notes), ["no_original"]);
    assert_eq!(drive.listing(), ["orphan"]);
}

#[test]
fn purging_a_folder_removes_a_link_inside_it_but_never_its_target() {
    let scratch = Scratch::new("purge-link");
    let drive = Drive::new(&scratch, "stick");
    let outside = scratch.dir("outside");
    fs::write(outside.join("precious.txt"), "keep me").unwrap();
    fs::create_dir_all(drive.file("Folder")).unwrap();
    symlink(&outside, drive.file("Folder/to-outside")).unwrap();
    symlink(outside.join("precious.txt"), drive.file("Folder/to-file")).unwrap();
    let item = drive.trashed("Folder", "Folder");

    let (work, mut noted, _owner) = work(request(JobKind::Purge, vec![item]), None);
    purging::purge_all(&work, |_: &Path| Some(drive.known())).unwrap();

    assert!(problems(&notes(&mut noted)).is_empty());
    assert!(drive.listing().is_empty());
    assert_eq!(
        fs::read_to_string(outside.join("precious.txt")).unwrap(),
        "keep me"
    );
}

#[test]
fn emptying_one_trash_leaves_the_others_whole() {
    let scratch = Scratch::new("empty-one");
    let emptied = Drive::new(&scratch, "stick");
    let other = Drive::new(&scratch, "disk");
    fs::write(emptied.file("a.txt"), "a").unwrap();
    emptied.trashed("a.txt", "a.txt");
    fs::create_dir_all(emptied.file("orphan folder/inner")).unwrap();
    fs::write(emptied.info("lost"), "[Trash Info]\nPath=lost\n").unwrap();
    fs::write(emptied.trash.join("directorysizes"), "").unwrap();
    fs::write(other.file("b.txt"), "b").unwrap();
    other.trashed("b.txt", "b.txt");

    let mut emptying = request(JobKind::Empty, Vec::new());
    emptying.sources = vec![emptied.trash.clone()];
    let (work, mut noted, _owner) = work(emptying, None);
    purging::emptied(&work, &[emptied.known()]).unwrap();

    assert!(problems(&notes(&mut noted)).is_empty());
    assert!(emptied.listing().is_empty());
    assert!(!emptied.trash.join("directorysizes").exists());
    assert_eq!(other.listing(), ["b.txt", "b.txt.trashinfo"]);
}

#[test]
fn a_restore_question_names_the_folder_the_items_go_back_to() {
    let scratch = Scratch::new("restore-into");
    let drive = Drive::new(&scratch, "stick");
    fs::create_dir_all(drive.top.join("docs/a")).unwrap();
    fs::create_dir_all(drive.top.join("docs/b")).unwrap();
    fs::write(drive.top.join("docs/a/x.txt"), "x").unwrap();
    fs::write(drive.top.join("docs/b/y.txt"), "y").unwrap();
    fs::write(drive.file("x.txt"), "x").unwrap();
    fs::write(drive.file("y.txt"), "y").unwrap();
    let one = drive.trashed("x.txt", "docs/a/x.txt");
    let two = drive.trashed("y.txt", "docs/b/y.txt");

    let asked = |items: Vec<TrashedItem>| {
        let notes = restored(
            &drive,
            request(JobKind::Restore, items),
            Some(Answer::All(ClashAnswer::Skip)),
        );
        let rows = notes
            .into_iter()
            .find_map(|note| match note {
                Note::Asking { rows, .. } => Some(rows),
                _ => None,
            })
            .unwrap();
        let mut job = Job::new(JobId(1), request(JobKind::Restore, Vec::new()), None, 0.0);
        job.clash_rows = rows;
        job.row(Instant::now(), None)["into"]
            .as_str()
            .unwrap()
            .to_owned()
    };

    assert_eq!(
        asked(vec![one.clone()]),
        drive.top.join("docs/a").to_string_lossy()
    );
    assert_eq!(
        asked(vec![one, two]),
        drive.top.join("docs").to_string_lossy()
    );
}
