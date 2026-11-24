use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, mpsc};

use serde_json::Value;

use super::super::files::archive::unlocked::Unlocked;
use super::job::{Answer, ClashAnswer, JobId, JobKind, Request};
use super::tests::{Scratch, problems};
use super::undo::{UndoPlan, Undoable};
use super::undo_tests::forget_trashed_from;
use super::work::{Controls, Note, Work};
use super::worker;
use crate::util::fingerprint::Fingerprint;
use crate::util::jobs::{PauseGate, StopOnDrop};

fn zipped(scratch: &Scratch, name: &str, files: &[(&str, &str)]) -> PathBuf {
    let tree = scratch.dir(&format!("{name}-tree"));
    for (path, text) in files {
        let path = tree.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let archive = scratch.0.join(name);
    let tops: Vec<String> = fs::read_dir(&tree)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    let made = Command::new("bsdtar")
        .arg("-a")
        .arg("-cf")
        .arg(&archive)
        .arg("-C")
        .arg(&tree)
        .args(&tops)
        .status()
        .unwrap();
    assert!(made.success());
    archive
}

fn extract(sources: &[PathBuf], into: &Path) -> Request {
    Request {
        kind: JobKind::Extract,
        sources: sources.to_vec(),
        into: Some(into.to_path_buf()),
        window: None,
        on_clash: None,
        retrying: false,
        trashed: Vec::new(),
        permissions: None,
        edits: Vec::new(),
    }
}

fn ran(request: Request, plan: Option<UndoPlan>, answer: impl Fn(&[Value]) -> Answer) -> Vec<Note> {
    ran_with_passwords(request, plan, answer, Vec::new(), Unlocked::default())
}

fn ran_with_passwords(
    request: Request,
    plan: Option<UndoPlan>,
    answer: impl Fn(&[Value]) -> Answer,
    passwords: Vec<Option<&str>>,
    unlocked: Unlocked,
) -> Vec<Note> {
    let mut passwords = passwords.into_iter();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let handle = runtime.handle().clone();
    let (notes, mut noted) = tokio::sync::mpsc::unbounded_channel();
    let (answers, answered) = mpsc::channel();
    let owner = StopOnDrop::default();
    let stop = owner.flag();
    let running = std::thread::spawn(move || {
        let controls = Controls {
            stop,
            pause: PauseGate::default(),
            answers: answered,
            notes,
        };
        let mut work = Work::new(JobId(1), request, Arc::default(), controls)
            .with_runtime(handle)
            .unlocking_with(unlocked);
        if let Some(plan) = plan {
            work = work.for_job(None, Some(Arc::new(plan)));
        }
        worker::run(&work);
    });
    let mut seen = Vec::new();
    while let Some((_, note)) = noted.blocking_recv() {
        if let Note::Asking { rows, .. } = &note {
            answers.send(answer(rows)).unwrap();
        }
        if let Note::Password { .. } = &note {
            let text = passwords.next().flatten().map(str::to_string);
            answers.send(Answer::Password(text)).unwrap();
        }
        seen.push(note);
    }
    running.join().unwrap();
    seen
}

fn never_asked(_: &[Value]) -> Answer {
    panic!("nothing should clash")
}

fn undone(notes: Vec<Note>) -> Vec<Note> {
    let items: Vec<Undoable> = notes
        .into_iter()
        .filter_map(|note| match note {
            Note::Undoable(item) => Some(item),
            _ => None,
        })
        .collect();
    assert!(!items.is_empty());
    let plan = UndoPlan {
        undoes: Some(JobKind::Extract),
        items,
    };
    ran(
        Request {
            kind: JobKind::Undo,
            into: None,
            ..extract(&[], Path::new("/"))
        },
        Some(plan),
        never_asked,
    )
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn mode_of(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

fn asked(notes: &[Note]) -> bool {
    notes.iter().any(|note| matches!(note, Note::Asking { .. }))
}

#[test]
fn one_top_folder_lands_as_is_and_a_clash_inside_it_is_asked() {
    let scratch = Scratch::new("extract-one-top");
    let archive = zipped(
        &scratch,
        "single.zip",
        &[("top/a.txt", "new"), ("top/sub/b.txt", "b")],
    );
    let into = scratch.dir("into");
    fs::create_dir(into.join("top")).unwrap();
    fs::write(into.join("top/a.txt"), "old").unwrap();
    fs::write(into.join("top/mine.txt"), "mine").unwrap();

    let inside = archive.join("top/a.txt").to_string_lossy().into_owned();
    let notes = ran(extract(&[archive], &into), None, |rows| {
        assert!(
            rows.iter().any(|row| row["name"] == "top/a.txt"),
            "{rows:?}"
        );
        assert!(
            rows.iter()
                .all(|row| row["source"]["path"].as_str() == Some(inside.as_str())),
            "{rows:?}"
        );
        Answer::All(ClashAnswer::Replace)
    });

    assert!(asked(&notes));
    assert!(problems(&notes).is_empty(), "{:?}", problems(&notes));
    assert_eq!(names(&into), ["top"]);
    assert_eq!(fs::read_to_string(into.join("top/a.txt")).unwrap(), "new");
    assert_eq!(fs::read_to_string(into.join("top/sub/b.txt")).unwrap(), "b");
    assert_eq!(
        fs::read_to_string(into.join("top/mine.txt")).unwrap(),
        "mine"
    );

    let notes = undone(notes);

    assert!(problems(&notes).is_empty(), "{:?}", problems(&notes));
    assert_eq!(fs::read_to_string(into.join("top/a.txt")).unwrap(), "old");
    assert_eq!(
        fs::read_to_string(into.join("top/mine.txt")).unwrap(),
        "mine"
    );
    assert!(!into.join("top/sub").exists());
    forget_trashed_from(&scratch.0);
}

#[test]
fn several_top_items_land_in_a_folder_named_after_the_archive() {
    let scratch = Scratch::new("extract-wrapped");
    let archive = zipped(
        &scratch,
        "photos.tar.gz",
        &[("a.jpg", "a"), ("b.jpg", "b"), ("more/c.jpg", "c")],
    );
    let into = scratch.dir("into");
    fs::create_dir(into.join("photos")).unwrap();

    let notes = ran(extract(&[archive], &into), None, never_asked);

    assert!(problems(&notes).is_empty(), "{:?}", problems(&notes));
    assert_eq!(names(&into), ["photos", "photos 2"]);
    assert_eq!(names(&into.join("photos 2")), ["a.jpg", "b.jpg", "more"]);
    assert!(names(&into.join("photos")).is_empty());
    assert_eq!(
        mode_of(&into.join("photos 2")),
        mode_of(&into.join("photos")),
        "the wrapping folder gets the mode any new folder gets"
    );

    let notes = undone(notes);

    assert!(problems(&notes).is_empty(), "{:?}", problems(&notes));
    assert_eq!(names(&into), ["photos"]);
    forget_trashed_from(&scratch.0);
}

#[test]
fn picked_entries_land_without_their_parents_and_nothing_is_left_staged() {
    let scratch = Scratch::new("extract-picked");
    let archive = zipped(
        &scratch,
        "deep.7z",
        &[
            ("top/sub/b.txt", "b"),
            ("top/sub/c.txt", "c"),
            ("top/d.txt", "d"),
        ],
    );
    let into = scratch.dir("into");

    let picks = [archive.join("top/sub/b.txt"), archive.join("top/d.txt")];
    let notes = ran(extract(&picks[..1], &into), None, never_asked);
    assert!(problems(&notes).is_empty(), "{:?}", problems(&notes));
    assert_eq!(names(&into), ["b.txt"]);

    let notes = ran(extract(&picks, &into), None, |_| {
        Answer::All(ClashAnswer::Skip)
    });
    assert_eq!(problems(&notes), ["failed"]);
    assert_eq!(names(&into), ["b.txt"]);

    let notes = ran(extract(&[archive.join("top/sub")], &into), None, |_| {
        Answer::All(ClashAnswer::KeepBoth)
    });
    assert!(problems(&notes).is_empty(), "{:?}", problems(&notes));
    assert_eq!(names(&into), ["b.txt", "sub"]);
    assert_eq!(names(&into.join("sub")), ["b.txt", "c.txt"]);
    assert!(
        names(&into)
            .iter()
            .all(|name| !name.contains(".mars-part-")),
        "{:?}",
        names(&into)
    );
}

fn passworded(scratch: &Scratch, name: &str, switches: &[&str]) -> PathBuf {
    let tree = scratch.dir(&format!("{name}-tree"));
    fs::create_dir_all(tree.join("top")).unwrap();
    fs::write(tree.join("top/a.txt"), "secret text").unwrap();
    let archive = scratch.0.join(name);
    let made = Command::new("7z")
        .args(["a", "-bd", "-psecret"])
        .args(switches)
        .arg(&archive)
        .arg("top")
        .current_dir(&tree)
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(made.success());
    archive
}

fn asked_passwords(notes: &[Note]) -> usize {
    notes
        .iter()
        .filter(|note| matches!(note, Note::Password { .. }))
        .count()
}

#[test]
fn an_encrypted_archive_asks_until_the_password_opens_it() {
    let scratch = Scratch::new("extract-password");
    for (name, switches) in [
        ("zipcrypto.zip", &["-tzip"][..]),
        ("aes.zip", &["-tzip", "-mem=AES256"][..]),
        ("content.7z", &[][..]),
        ("headers.7z", &["-mhe=on"][..]),
    ] {
        let archive = passworded(&scratch, name, switches);
        let into = scratch.dir(&format!("into-{name}"));
        let notes = ran_with_passwords(
            extract(&[archive], &into),
            None,
            never_asked,
            vec![Some("wrong"), Some("secret")],
            Unlocked::default(),
        );
        assert_eq!(asked_passwords(&notes), 2, "{name}");
        assert!(
            problems(&notes).is_empty(),
            "{name}: {:?}",
            problems(&notes)
        );
        assert!(
            notes.iter().any(|note| matches!(note, Note::PasswordTaken)),
            "{name}"
        );
        assert_eq!(
            fs::read_to_string(into.join("top/a.txt")).unwrap(),
            "secret text",
            "{name}"
        );
        assert_eq!(names(&into), ["top"], "{name}");
    }
    forget_trashed_from(&scratch.0);
}

#[test]
fn a_canceled_password_leaves_nothing_behind() {
    let scratch = Scratch::new("extract-no-password");
    let archive = passworded(&scratch, "headers.7z", &["-mhe=on"]);
    let into = scratch.dir("into");
    let notes = ran_with_passwords(
        extract(&[archive], &into),
        None,
        never_asked,
        vec![None],
        Unlocked::default(),
    );
    assert_eq!(asked_passwords(&notes), 1);
    assert_eq!(problems(&notes), ["encrypted"]);
    assert!(names(&into).is_empty(), "{:?}", names(&into));
}

#[test]
fn an_archive_unlocked_while_browsing_is_not_asked_for_again() {
    let scratch = Scratch::new("extract-unlocked");
    let unlocked = Unlocked::default();
    let archive = passworded(&scratch, "headers.7z", &["-mhe=on"]);
    unlocked.keep(Fingerprint::read_through_links(&archive).unwrap(), "secret");
    let into = scratch.dir("into");
    let notes = ran_with_passwords(
        extract(&[archive.join("top/a.txt")], &into),
        None,
        never_asked,
        Vec::new(),
        unlocked.clone(),
    );
    assert_eq!(asked_passwords(&notes), 0);
    assert!(problems(&notes).is_empty(), "{:?}", problems(&notes));
    assert_eq!(
        fs::read_to_string(into.join("a.txt")).unwrap(),
        "secret text"
    );

    fs::remove_file(&archive).unwrap();
    let remade = passworded(&scratch, "headers.7z", &["-mhe=on"]);
    let again = scratch.dir("again");
    let notes = ran_with_passwords(
        extract(&[remade.join("top/a.txt")], &again),
        None,
        never_asked,
        vec![Some("secret")],
        unlocked,
    );
    assert_eq!(asked_passwords(&notes), 1);
    assert_eq!(
        fs::read_to_string(again.join("a.txt")).unwrap(),
        "secret text"
    );
}
