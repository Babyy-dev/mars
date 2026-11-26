use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::commands;
use super::trash::steps::{self, Step};
use super::trash::{self, TrashPlace, own_drive_trash, usable_in};

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let root =
            std::env::temp_dir().join(format!("mars-trash-batch-{}-{name}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(&root).unwrap();
        Scratch(root)
    }

    fn file(&self, path: &str) -> PathBuf {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, path.to_string_lossy().as_bytes()).unwrap();
        path
    }

    fn lock(&self, folder: &str) {
        fs::set_permissions(self.0.join(folder), fs::Permissions::from_mode(0o500)).unwrap();
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        for entry in walk(&self.0) {
            fs::set_permissions(entry, fs::Permissions::from_mode(0o700)).ok();
        }
        fs::remove_dir_all(&self.0).ok();
    }
}

fn walk(folder: &Path) -> Vec<PathBuf> {
    let mut found = vec![folder.to_path_buf()];
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            fs::set_permissions(entry.path(), fs::Permissions::from_mode(0o700)).ok();
            found.extend(walk(&entry.path()));
        }
    }
    found
}

fn infos_named(trash: &Path, prefix: &str) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(trash.join("info"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(prefix))
        .collect();
    names.sort();
    names
}

#[test]
fn files_trash_stops_at_an_item_that_cannot_move_and_leaves_no_info_for_the_rest() {
    let scratch = Scratch::new("stops");
    let tag = format!("stops-{}", std::process::id());
    let first = scratch.file(&format!("free/{tag}-1.txt"));
    let second = scratch.file(&format!("free/{tag}-2.txt"));
    let stuck = scratch.file(&format!("stuck/{tag}-3.txt"));
    let after = scratch.file(&format!("free/{tag}-4.txt"));
    scratch.lock("stuck");
    steps::taken();

    let failure = commands::trash(&[first.clone(), second.clone(), stuck.clone(), after.clone()])
        .err()
        .unwrap();

    assert_eq!(
        failure
            .moved
            .iter()
            .map(|one| one.original.clone())
            .collect::<Vec<_>>(),
        [first.clone(), second.clone()]
    );
    assert!(stuck.exists() && after.exists());
    assert!(!first.exists() && !second.exists());
    let trash = &failure.moved[0].trash;
    assert_eq!(
        infos_named(trash, &tag),
        [
            format!("{tag}-1.txt.trashinfo"),
            format!("{tag}-2.txt.trashinfo")
        ]
    );
    assert_eq!(
        steps::taken(),
        [vec![Step::Synced; 4], vec![Step::Moved; 2]].concat()
    );
    for trashed in &failure.moved {
        trash::restored(trashed).unwrap();
    }
}

#[test]
fn an_info_file_one_trash_refuses_leaves_the_items_bound_for_another_trash_whole() {
    let scratch = Scratch::new("mixed");
    let good_top = scratch.0.join("good");
    let bad_top = scratch.0.join("bad");
    let a1 = scratch.file("good/a1.txt");
    let b1 = scratch.file("bad/b1.txt");
    let a2 = scratch.file("good/a2.txt");
    let place = |top: &Path| TrashPlace::Drive {
        top: top.to_path_buf(),
    };
    let usable_good = usable_in(place(&good_top), &a1).unwrap();
    let usable_bad = usable_in(place(&bad_top), &b1).unwrap();
    let usable_good_too = usable_in(place(&good_top), &a2).unwrap();
    fs::set_permissions(
        own_drive_trash(&bad_top).join("info"),
        fs::Permissions::from_mode(0o500),
    )
    .unwrap();
    steps::taken();

    let mut first = trash::recorded(&a1, &a1, &usable_good).unwrap();
    let refused = trash::recorded(&b1, &b1, &usable_bad);
    let mut third = trash::recorded(&a2, &a2, &usable_good_too).unwrap();
    trash::made_durable([&mut first, &mut third]);
    let moved = [first.moved_in().unwrap(), third.moved_in().unwrap()];

    assert_eq!(
        refused.err().unwrap().kind(),
        std::io::ErrorKind::PermissionDenied
    );
    assert!(b1.exists() && !a1.exists() && !a2.exists());
    assert_eq!(moved.map(|one| one.original), [a1, a2]);
    let good_trash = own_drive_trash(&good_top);
    assert_eq!(
        infos_named(&good_trash, "a"),
        ["a1.txt.trashinfo", "a2.txt.trashinfo"]
    );
    let info = fs::read_to_string(good_trash.join("info/a2.txt.trashinfo")).unwrap();
    assert!(info.contains("\nPath=a2.txt\n"), "{info}");
    assert!(infos_named(&own_drive_trash(&bad_top), "").is_empty());
    assert_eq!(
        steps::taken(),
        [Step::Synced, Step::Synced, Step::Moved, Step::Moved]
    );
}

#[test]
fn a_batch_dropped_before_it_moves_takes_its_info_files_with_it() {
    let scratch = Scratch::new("dropped");
    let top = scratch.0.join("top");
    let item = scratch.file("top/kept.txt");
    let usable = usable_in(TrashPlace::Drive { top: top.clone() }, &item).unwrap();
    let mut recorded = trash::recorded(&item, &item, &usable).unwrap();
    assert_eq!(
        infos_named(&own_drive_trash(&top), ""),
        ["kept.txt.trashinfo"]
    );

    trash::made_durable([&mut recorded]);
    drop(recorded);

    assert!(item.exists());
    assert!(infos_named(&own_drive_trash(&top), "").is_empty());
}

#[test]
fn an_info_file_another_writer_put_in_its_place_is_never_removed() {
    let scratch = Scratch::new("replaced-info");
    let top = scratch.0.join("top");
    let item = scratch.file("top/kept.txt");
    let usable = usable_in(TrashPlace::Drive { top: top.clone() }, &item).unwrap();
    let recorded = trash::recorded(&item, &item, &usable).unwrap();
    let info = own_drive_trash(&top).join("info/kept.txt.trashinfo");
    fs::remove_file(&info).unwrap();
    fs::write(&info, "[Trash Info]\nPath=elsewhere.txt\n").unwrap();

    drop(recorded);

    assert!(item.exists());
    assert_eq!(
        fs::read_to_string(&info).unwrap(),
        "[Trash Info]\nPath=elsewhere.txt\n"
    );
}

#[test]
fn an_info_file_swept_away_while_its_batch_waited_is_written_again_before_the_item_moves() {
    let scratch = Scratch::new("swept-info");
    let top = scratch.0.join("top");
    let item = scratch.file("top/kept.txt");
    let usable = usable_in(TrashPlace::Drive { top: top.clone() }, &item).unwrap();
    let mut recorded = trash::recorded(&item, &item, &usable).unwrap();
    trash::made_durable([&mut recorded]);
    let trash = own_drive_trash(&top);
    fs::remove_file(trash.join("info/kept.txt.trashinfo")).unwrap();

    let trashed = recorded.moved_in().unwrap();

    let info = fs::read_to_string(
        trash
            .join("info")
            .join(format!("{}.trashinfo", trashed.name.to_string_lossy())),
    )
    .unwrap();
    assert!(info.contains("Path=kept.txt"));
    assert!(trash.join("files").join(&trashed.name).exists());
}

#[test]
fn an_item_never_moves_in_under_another_writers_info_file() {
    let scratch = Scratch::new("taken-info");
    let top = scratch.0.join("top");
    let item = scratch.file("top/kept.txt");
    let usable = usable_in(TrashPlace::Drive { top: top.clone() }, &item).unwrap();
    let recorded = trash::recorded(&item, &item, &usable).unwrap();
    let trash = own_drive_trash(&top);
    let theirs = trash.join("info/kept.txt.trashinfo");
    fs::remove_file(&theirs).unwrap();
    fs::write(&theirs, "[Trash Info]\nPath=elsewhere.txt\n").unwrap();

    let trashed = recorded.moved_in().unwrap();

    assert_eq!(trashed.name, "kept.txt.2");
    assert_eq!(
        fs::read_to_string(&theirs).unwrap(),
        "[Trash Info]\nPath=elsewhere.txt\n"
    );
    assert!(trash.join("files/kept.txt.2").exists());
    assert!(!trash.join("files/kept.txt").exists());
}
