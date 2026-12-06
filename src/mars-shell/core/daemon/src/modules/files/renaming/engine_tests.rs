use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use jiff::civil::date;
use serde_json::{Value, json};

use super::super::mime::{Kind, MimeDb};
use super::super::photo::Shot;
use super::batch::{Batch, EntryKind, FolderRules, Gathering, Item, NotGathered};
use super::checks::{Row, checked};
use super::facts::{FactCache, Facts, SongTags};
use super::namer::{Named, Namer};
use super::naming_all::NamingAll;
use super::planned::{PlannedRename, Refusal, planned_renames};
use super::rule::Rule;
use crate::util::jobs::StopFlag;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let root =
            std::env::temp_dir().join(format!("mars-renaming-{name}-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(&root).unwrap();
        Scratch(root)
    }

    fn file(&self, relative: &str) -> PathBuf {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, relative).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn rule(asked: &Value) -> Rule {
    Rule::from_args(&json!({ "rule": asked })).unwrap()
}

fn item(path: &str, kind: EntryKind) -> Item {
    let path = PathBuf::from(path);
    let folder = path.parent().unwrap().to_path_buf();
    Item {
        name: path.file_name().unwrap().to_os_string(),
        shown_name: path.file_name().unwrap().to_string_lossy().into_owned(),
        kind,
        regular: kind == EntryKind::File,
        file_kind: if kind == EntryKind::Folder {
            Kind::Folder
        } else {
            Kind::Other
        },
        mime: String::new(),
        modified_at: None,
        modified: Some(date(2026, 10, 3).at(9, 14, 22, 0)),
        size: 0,
        folder_name: folder.file_name().unwrap().to_os_string(),
        folder,
        under: String::new(),
        path,
    }
}

fn file(path: &str) -> Item {
    item(path, EntryKind::File)
}

fn batch_of(items: Vec<Item>) -> Batch {
    let folders = items
        .iter()
        .map(|item| (item.folder.clone(), FolderRules::default()))
        .collect();
    Batch {
        items,
        folders,
        inside: None,
        capped: false,
    }
}

fn rows_of(asked: &Value, batch: &Batch) -> Vec<Row> {
    let rule = rule(asked);
    let namer = Namer::new(&rule).unwrap();
    let facts = FactCache::default();
    let naming = NamingAll {
        batch,
        namer: &namer,
        facts: &facts,
    };
    let named = naming
        .named(&StopFlag::default(), &mut |_: &[Named]| {})
        .unwrap();
    checked(batch, &named, rule.change)
}

fn new_names(rows: &[Row]) -> Vec<&str> {
    rows.iter()
        .map(|row| row.new_name.to_str().unwrap())
        .collect()
}

fn bad(rows: &[Row]) -> Vec<Option<&str>> {
    rows.iter().map(|row| row.bad.as_deref()).collect()
}

#[test]
fn pieces_join_in_order_and_the_extension_stays() {
    let batch = batch_of(vec![
        file("/t/trip/IMG_1.jpg"),
        file("/t/trip/IMG_2.JPG"),
        file("/t/trip/notes.tar.gz"),
    ]);
    let rows = rows_of(
        &json!({"pieces": [{"text": "Lisbon "}, {"piece": "number", "digits": 3}, {"text": " "}, {"piece": "folder"}]}),
        &batch,
    );
    assert_eq!(
        new_names(&rows),
        [
            "Lisbon 001 trip.jpg",
            "Lisbon 002 trip.JPG",
            "Lisbon 003 trip.tar.gz"
        ]
    );
    assert!(rows.iter().all(|row| row.changed && row.bad.is_none()));
}

#[test]
fn the_old_name_alone_changes_nothing() {
    let batch = batch_of(vec![
        file("/t/a/IMG_1.jpg"),
        item("/t/a/Receipts", EntryKind::Folder),
    ]);
    let rows = rows_of(&json!({"pieces": [{"piece": "name"}]}), &batch);
    assert_eq!(new_names(&rows), ["IMG_1.jpg", "Receipts"]);
    assert!(rows.iter().all(|row| !row.changed));
}

#[test]
fn numbers_restart_per_folder_and_rows_that_take_no_part_use_none() {
    let batch = batch_of(vec![
        file("/t/one/a.x"),
        item("/t/one/folder", EntryKind::Folder),
        file("/t/one/b.y"),
        file("/t/two/c.z"),
    ]);
    let running = rows_of(
        &json!({"pieces": [{"piece": "number", "start": 10, "step": 5}], "change": "extension"}),
        &batch,
    );
    assert_eq!(new_names(&running), ["a.10", "folder", "b.15", "c.20"]);
    assert_eq!(
        running[1].note.as_deref(),
        Some("Folders have no extension")
    );
    let per_folder = rows_of(
        &json!({"pieces": [{"piece": "number", "start": 1, "digits": 1}], "change": "extension", "per_folder": true}),
        &batch,
    );
    assert_eq!(new_names(&per_folder), ["a.1", "folder", "b.2", "c.1"]);
}

#[test]
fn case_applies_to_the_joined_part_only() {
    let batch = batch_of(vec![file("/t/a/the BIG day-out (draft).JPG")]);
    let cases = [
        ("title", "The Big Day-Out (Draft).JPG"),
        ("sentence", "The big day-out (draft).JPG"),
        ("upper", "THE BIG DAY-OUT (DRAFT).JPG"),
        ("lower", "the big day-out (draft).JPG"),
        ("keep", "the BIG day-out (draft).JPG"),
    ];
    for (case, expected) in cases {
        let rows = rows_of(
            &json!({"pieces": [{"piece": "name"}], "case": case}),
            &batch,
        );
        assert_eq!(new_names(&rows), [expected], "{case}");
    }
}

#[test]
fn change_says_which_part_the_pieces_replace() {
    let batch = batch_of(vec![
        file("/t/a/photo.jpeg"),
        item("/t/a/Album.old", EntryKind::Folder),
    ]);
    let extension = rows_of(
        &json!({"pieces": [{"text": "jpg"}], "change": "extension"}),
        &batch,
    );
    assert_eq!(new_names(&extension), ["photo.jpg", "Album.old"]);
    assert!(extension[0].warns.is_empty());
    let both = rows_of(
        &json!({"pieces": [{"piece": "name", "find": ".jpeg", "replace": ".png"}], "change": "both"}),
        &batch,
    );
    assert_eq!(new_names(&both), ["photo.png", "Album.old"]);
    assert_eq!(both[0].warns, ["Extension changes from .jpeg to .png"]);
    let removed = rows_of(
        &json!({"pieces": [{"piece": "name", "find": ".jpeg"}], "change": "both"}),
        &batch,
    );
    assert_eq!(removed[0].warns, ["Extension .jpeg is removed"]);
}

#[test]
fn find_and_replace_work_on_the_old_name_plainly_or_by_pattern() {
    let batch = batch_of(vec![file("/t/a/IMG_0042 img copy.jpg")]);
    let plain = rows_of(
        &json!({"pieces": [{"piece": "name", "find": "img", "replace": "Pic"}]}),
        &batch,
    );
    assert_eq!(new_names(&plain), ["Pic_0042 Pic copy.jpg"]);
    let first_only = rows_of(
        &json!({"pieces": [{"piece": "name", "find": "img", "replace": "Pic", "every": false}]}),
        &batch,
    );
    assert_eq!(new_names(&first_only), ["Pic_0042 img copy.jpg"]);
    let matching_case = rows_of(
        &json!({"pieces": [{"piece": "name", "find": "img", "replace": "Pic", "match_case": true}]}),
        &batch,
    );
    assert_eq!(new_names(&matching_case), ["IMG_0042 Pic copy.jpg"]);
    let groups = rows_of(
        &json!({"pieces": [{"piece": "name", "find": "^IMG_(\\d+).*$", "replace": "$1", "regex": true}]}),
        &batch,
    );
    assert_eq!(new_names(&groups), ["0042.jpg"]);
    let literal_dollar = rows_of(
        &json!({"pieces": [{"piece": "name", "find": "copy", "replace": "$1"}]}),
        &batch,
    );
    assert_eq!(new_names(&literal_dollar), ["IMG_0042 img $1.jpg"]);
}

#[test]
fn a_pattern_that_does_not_compile_is_an_error_not_a_row() {
    let broken = rule(&json!({"pieces": [{"piece": "name", "find": "(", "regex": true}]}));
    let error = Namer::new(&broken).err().unwrap().to_string();
    assert!(error.starts_with("That pattern isn't valid: "), "{error}");
    assert!(!error.contains('\n'), "{error}");
}

#[test]
fn bad_rule_shapes_are_refused() {
    for asked in [
        json!({"pieces": [{"piece": "number", "digits": 12}]}),
        json!({"pieces": [{"piece": "lens"}]}),
        json!({"pieces": [], "case": "shouting"}),
        json!(null),
    ] {
        assert!(
            Rule::from_args(&json!({ "rule": asked })).is_err(),
            "{asked}"
        );
    }
}

#[test]
fn a_missing_detail_drops_its_piece_and_the_separator_beside_it() {
    let photo = file("/t/a/IMG_1.jpg");
    let asked = rule(&json!({"pieces": [{"piece": "name"}, {"text": " - "}, {"piece": "camera"}]}));
    let namer = Namer::new(&asked).unwrap();
    let missing = namer.named(&photo, 0, &Facts::default());
    assert_eq!(missing.new_name, "IMG_1.jpg");
    assert_eq!(missing.warns, ["No camera for this file"]);
    let facts = Facts {
        photo: Shot {
            camera: Some("Pixel 9".into()),
            ..Shot::default()
        },
        song: SongTags::default(),
    };
    assert_eq!(
        namer.named(&photo, 0, &facts).new_name,
        "IMG_1 - Pixel 9.jpg"
    );
    let only_tags = Namer::new(&rule(
        &json!({"pieces": [{"piece": "artist"}, {"text": " – "}, {"piece": "title"}]}),
    ))
    .unwrap();
    let nothing = only_tags.named(&photo, 0, &Facts::default());
    assert_eq!(nothing.new_name, "IMG_1.jpg");
    assert!(!nothing.takes_part());
    assert_eq!(nothing.note.as_deref(), Some("Nothing to name it from"));
    assert!(nothing.warns.is_empty());
}

fn new_name_of(pieces: &Value, name: &str) -> String {
    let namer = Namer::new(&rule(&json!({ "pieces": pieces }))).unwrap();
    namer
        .named(&file(name), 0, &Facts::default())
        .new_name
        .into_string()
        .unwrap()
}

#[test]
fn a_gap_keeps_one_separator_and_never_touches_the_old_name() {
    assert_eq!(
        new_name_of(
            &json!([{"piece": "name"}, {"text": " - "}, {"piece": "camera"}, {"text": " - "}, {"piece": "name"}]),
            "/t/a/A.jpg"
        ),
        "A - A.jpg"
    );
    assert_eq!(
        new_name_of(
            &json!([{"piece": "camera"}, {"text": " - "}, {"piece": "artist"}, {"text": "_v2"}]),
            "/t/a/A.jpg"
        ),
        "v2.jpg"
    );
    assert_eq!(
        new_name_of(
            &json!([{"piece": "name"}, {"text": " "}, {"piece": "camera"}]),
            "/t/a/Soul  Surfer_-.mkv"
        ),
        "Soul  Surfer_-.mkv"
    );
    let number = json!({"piece": "number", "start": 1, "step": 1, "digits": 2});
    assert_eq!(
        new_name_of(
            &json!([{"piece": "name"}, {"text": " - "}, {"piece": "camera"}, number]),
            "/t/a/A.jpg"
        ),
        "A - 01.jpg"
    );
}

#[test]
fn a_piece_that_comes_out_empty_leaves_like_a_missing_one() {
    let emptied = json!({"piece": "name", "find": "copy"});
    let number = json!({"piece": "number", "start": 1, "step": 1, "digits": 2});
    assert_eq!(
        new_name_of(&json!([emptied, {"text": " - "}, number]), "/t/a/copy.txt"),
        "01.txt"
    );
    assert_eq!(
        new_name_of(&json!([number, {"text": " - "}, emptied]), "/t/a/copy.txt"),
        "01.txt"
    );
}

#[test]
fn spaces_typed_at_either_end_are_dropped() {
    assert_eq!(
        new_name_of(
            &json!([{"piece": "name", "find": ".", "replace": " "}, {"text": " "}]),
            "/t/a/Titanic.1997.mp4"
        ),
        "Titanic 1997.mp4"
    );
    assert_eq!(
        new_name_of(
            &json!([{"text": "  "}, {"piece": "name"}]),
            "/t/a/Soul Surfer.mkv"
        ),
        "Soul Surfer.mkv"
    );
}

#[test]
fn dates_come_from_the_camera_clock_or_fall_back_to_modified() {
    let photo = file("/t/a/IMG_1.jpg");
    let formats = [
        ("day", "2026-10-03.jpg"),
        ("day_time", "2026-10-03 09.14.22.jpg"),
        ("compact", "20261003_091422.jpg"),
        ("long", "3 Oct 2026.jpg"),
    ];
    for (format, expected) in formats {
        let namer = Namer::new(&rule(
            &json!({"pieces": [{"piece": "modified", "format": format}]}),
        ))
        .unwrap();
        assert_eq!(namer.named(&photo, 0, &Facts::default()).new_name, expected);
    }
    let taken = Namer::new(&rule(&json!({"pieces": [{"piece": "taken"}]}))).unwrap();
    let fallback = taken.named(&photo, 0, &Facts::default());
    assert_eq!(fallback.new_name, "2026-10-03.jpg");
    assert_eq!(fallback.warns, ["No date taken, used date modified"]);
    let facts = Facts {
        photo: Shot {
            taken: Some(date(2025, 1, 9).at(18, 0, 1, 0)),
            ..Shot::default()
        },
        song: SongTags::default(),
    };
    let shot = taken.named(&photo, 0, &facts);
    assert_eq!(shot.new_name, "2025-01-09.jpg");
    assert!(shot.warns.is_empty());
}

#[test]
fn song_tags_fill_their_pieces_and_the_track_has_two_digits() {
    let song = file("/t/a/track03.mp3");
    let namer = Namer::new(&rule(
        &json!({"pieces": [{"piece": "track"}, {"text": " "}, {"piece": "artist"}, {"text": " - "}, {"piece": "title"}]}),
    ))
    .unwrap();
    let facts = Facts {
        photo: Shot::default(),
        song: SongTags {
            artist: Some("Alice Band".into()),
            album: None,
            title: Some("Low Tide".into()),
            track: Some(3),
        },
    };
    assert_eq!(
        namer.named(&song, 0, &facts).new_name,
        "03 Alice Band - Low Tide.mp3"
    );
}

#[test]
fn names_that_cannot_be_used_are_bad_with_a_reason() {
    let batch = batch_of(vec![file("/t/a/one.txt")]);
    let long = "x".repeat(300);
    let cases = [
        (
            json!({"pieces": [{"text": "a/b"}]}),
            "A name can't hold \"/\" or a null character",
        ),
        (
            json!({"pieces": [{"text": ".."}], "change": "both"}),
            "A name can't be \".\" or \"..\"",
        ),
        (
            json!({"pieces": [{"text": "  "}], "change": "both"}),
            "The new name is empty",
        ),
        (
            json!({"pieces": [{"text": long}]}),
            "Too long: 304 bytes, the most is 255",
        ),
    ];
    for (asked, reason) in cases {
        let rows = rows_of(&asked, &batch);
        assert_eq!(bad(&rows), [Some(reason)], "{asked}");
    }
}

#[test]
fn a_name_two_rows_end_on_or_one_already_in_the_folder_is_bad() {
    let mut batch = batch_of(vec![
        file("/t/a/a.txt"),
        file("/t/a/b.txt"),
        file("/t/b/c.txt"),
    ]);
    let same = rows_of(&json!({"pieces": [{"text": "same"}]}), &batch);
    assert_eq!(
        bad(&same),
        [
            Some("Another item would also be named \"same.txt\""),
            Some("Another item would also be named \"same.txt\""),
            None
        ]
    );
    batch
        .folders
        .get_mut(Path::new("/t/b"))
        .unwrap()
        .others
        .insert("same.txt".into());
    let outside = rows_of(&json!({"pieces": [{"text": "same"}]}), &batch);
    assert_eq!(
        outside[2].bad.as_deref(),
        Some("\"same.txt\" is already in this folder")
    );
}

#[test]
fn a_case_folding_drive_compares_names_without_case() {
    let mut batch = batch_of(vec![file("/t/stick/a.txt"), file("/t/stick/b.txt")]);
    let rules = batch.folders.get_mut(Path::new("/t/stick")).unwrap();
    rules.folds_case = true;
    rules.others = HashSet::from([OsString::from("photo.txt")]);
    let rows = rows_of(
        &json!({"pieces": [{"piece": "name", "find": "^a$", "replace": "PHOTO", "regex": true}]}),
        &batch,
    );
    assert_eq!(
        bad(&rows),
        [Some("\"PHOTO.txt\" is already in this folder"), None]
    );
    let only_case = rows_of(
        &json!({"pieces": [{"piece": "name"}], "case": "upper"}),
        &batch,
    );
    assert_eq!(bad(&only_case), [None, None]);
    assert_eq!(new_names(&only_case), ["A.txt", "B.txt"]);
}

#[test]
fn a_drive_with_windows_name_rules_refuses_their_characters() {
    let mut batch = batch_of(vec![file("/t/usb/a.txt")]);
    batch
        .folders
        .get_mut(Path::new("/t/usb"))
        .unwrap()
        .windows_names = true;
    let rows = rows_of(&json!({"pieces": [{"text": "12:30"}]}), &batch);
    assert!(
        rows[0]
            .bad
            .as_deref()
            .unwrap()
            .starts_with("This drive can't hold")
    );
}

#[test]
fn swapping_two_names_is_not_a_clash() {
    let batch = batch_of(vec![file("/t/a/2"), file("/t/a/1")]);
    let rows = rows_of(
        &json!({"pieces": [{"piece": "number", "digits": 1}], "change": "both"}),
        &batch,
    );
    assert_eq!(new_names(&rows), ["1", "2"]);
    assert_eq!(bad(&rows), [None, None]);
}

#[test]
fn warnings_name_what_the_user_may_not_expect() {
    let batch = batch_of(vec![file("/t/a/notes.txt")]);
    let hidden = rows_of(
        &json!({"pieces": [{"text": "."}, {"piece": "name", "find": ".txt", "replace": " "}], "change": "both"}),
        &batch,
    );
    assert_eq!(
        hidden[0].warns,
        [
            "Starts with a dot, so it will be hidden",
            "Starts or ends with a space",
            "Extension .txt is removed"
        ]
    );
}

fn system_types() -> MimeDb {
    MimeDb::from_folders(vec![PathBuf::from("/usr/share/mime")])
}

#[test]
fn inside_folders_follow_their_folder_by_name_without_hidden_ones() {
    let scratch = Scratch::new("inside");
    let album = scratch.0.join("Album");
    scratch.file("Album/b 10.jpg");
    scratch.file("Album/b 9.jpg");
    scratch.file("Album/.hidden");
    scratch.file("Album/Day 2/x.jpg");
    let loose = scratch.file("loose.txt");
    let asked = rule(&json!({"pieces": [{"piece": "name"}], "inside": true}));
    let mime = system_types();
    let mut counted = Vec::new();
    let batch = Batch::gathered(
        &[album, loose],
        &asked,
        &mut Gathering {
            mime: &mime,
            stop: &StopFlag::default(),
            counted: &mut |inside: usize| counted.push(inside),
        },
    )
    .ok()
    .unwrap();
    let shown: Vec<(String, &str)> = batch
        .items
        .iter()
        .map(|item| (item.under.clone(), item.shown_name.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            (String::new(), "Album"),
            ("Album/".into(), "b 9.jpg"),
            ("Album/".into(), "b 10.jpg"),
            ("Album/".into(), "Day 2"),
            ("Album/Day 2/".into(), "x.jpg"),
            (String::new(), "loose.txt"),
        ]
    );
    assert_eq!(batch.inside, Some(4));
    assert_eq!(counted.last(), Some(&4));
    assert!(!batch.capped);
}

fn gathered(paths: &[PathBuf], asked: &Value) -> Result<Batch, NotGathered> {
    let mime = system_types();
    Batch::gathered(
        paths,
        &rule(asked),
        &mut Gathering {
            mime: &mime,
            stop: &StopFlag::default(),
            counted: &mut |_: usize| {},
        },
    )
}

fn planned(paths: &[PathBuf], asked: &Value) -> Result<Vec<PlannedRename>, Refusal> {
    let batch = gathered(paths, asked).ok().unwrap();
    planned_renames(&batch, &rows_of(asked, &batch))
}

#[test]
fn a_path_through_a_file_is_inside_an_archive() {
    let scratch = Scratch::new("archive");
    let archive = scratch.file("photos.zip");
    let asked = json!({"pieces": [{"piece": "name"}]});
    let refused = gathered(&[archive.join("a.jpg")], &asked);
    assert!(matches!(refused, Err(NotGathered::InsideAnArchive)));
}

#[test]
fn a_plan_holds_only_the_rows_that_change_and_refuses_bad_ones() {
    let scratch = Scratch::new("plan");
    let first = scratch.file("a.txt");
    let second = scratch.file("b.txt");
    let kept = scratch.file("01.txt");
    let asked = json!({"pieces": [{"piece": "number"}]});
    let refused = planned(&[first.clone(), second.clone()], &asked);
    assert!(matches!(refused, Err(Refusal::BadNames { count: 1 })));
    fs::remove_file(kept).unwrap();
    let plan = planned(&[first.clone(), second.clone()], &asked).unwrap();
    assert_eq!(
        plan,
        [
            PlannedRename {
                from: first,
                to: "01.txt".into()
            },
            PlannedRename {
                from: second,
                to: "02.txt".into()
            },
        ]
    );
    let same = json!({"pieces": [{"piece": "name"}]});
    assert!(
        planned(&[scratch.0.join("a.txt")], &same)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn bytes_that_are_not_text_stay_as_they_were() {
    let mut odd = file("/t/a/x");
    odd.name = OsString::from_vec(b"Caf\xe9 photo.JPG".to_vec());
    odd.shown_name = odd.name.to_string_lossy().into_owned();
    let batch = batch_of(vec![odd]);
    let new_name = |asked: Value| rows_of(&asked, &batch)[0].new_name.as_bytes().to_vec();
    assert_eq!(
        new_name(json!({"pieces": [{"piece": "name"}], "case": "lower"})),
        b"caf\xe9 photo.JPG"
    );
    assert_eq!(
        new_name(json!({"pieces": [{"piece": "name"}], "case": "upper", "change": "both"})),
        b"CAF\xe9 PHOTO.JPG"
    );
    assert_eq!(
        new_name(json!({"pieces": [{"piece": "name"}], "case": "title"})),
        b"Caf\xe9 Photo.JPG"
    );
    assert_eq!(
        new_name(json!({"pieces": [{"piece": "name", "find": "photo", "replace": "pic"}]})),
        b"Caf\xe9 pic.JPG"
    );
    assert_eq!(
        new_name(json!({"pieces": [{"piece": "name"}], "case": "lower", "change": "extension"})),
        b"Caf\xe9 photo.jpg"
    );
    assert!(
        rows_of(&json!({"pieces": [{"text": "x"}]}), &batch)[0]
            .warns
            .is_empty()
    );
}

#[test]
fn a_windows_device_name_on_such_a_drive_is_warned_not_refused() {
    let mut batch = batch_of(vec![file("/t/usb/a.txt"), file("/t/home/b.txt")]);
    batch
        .folders
        .get_mut(Path::new("/t/usb"))
        .unwrap()
        .windows_names = true;
    let rows = rows_of(&json!({"pieces": [{"text": "con"}]}), &batch);
    assert_eq!(bad(&rows), [None, None]);
    assert_eq!(
        rows[0].warns,
        ["Windows keeps this name for a device, so it may not open there"]
    );
    assert!(rows[1].warns.is_empty());
}

#[test]
fn the_same_new_name_in_two_folders_is_no_clash() {
    let batch = batch_of(vec![file("/t/a/x.txt"), file("/t/b/x.txt")]);
    let rows = rows_of(&json!({"pieces": [{"text": "y"}]}), &batch);
    assert_eq!(new_names(&rows), ["y.txt", "y.txt"]);
    assert_eq!(bad(&rows), [None, None]);
}
