use std::fs;
use std::path::{Path, PathBuf};

use super::super::files::trash::{MountTable, TrashPlace, mounts};
use super::lookup;

struct Top {
    path: PathBuf,
}

impl Top {
    fn new(name: &str) -> Top {
        let path =
            std::env::temp_dir().join(format!("mars-trash-lookup-{}-{name}", std::process::id()));
        fs::remove_dir_all(&path).ok();
        fs::create_dir_all(&path).unwrap();
        Top { path }
    }

    fn stray_trash(&self) -> PathBuf {
        let uid = rustix::process::getuid().as_raw();
        let trash = self.path.join(format!(".Trash-{uid}"));
        fs::create_dir_all(trash.join("files")).unwrap();
        fs::create_dir_all(trash.join("info")).unwrap();
        fs::write(trash.join("files/a.txt"), "a").unwrap();
        fs::write(
            trash.join("info/a.txt.trashinfo"),
            "[Trash Info]\nPath=a.txt\nDeletionDate=2026-11-22T10:00:00\n",
        )
        .unwrap();
        trash
    }

    fn mounted_as(&self, file_system: &str) -> MountTable {
        let table = format!(
            "22 1 259:2 / / rw - ext4 /dev/a rw\n40 22 0:50 / {} rw - {file_system} x rw\n",
            self.path.display()
        );
        MountTable::new(mounts(&table), Path::new("/nowhere/.local/share/Trash"))
    }
}

impl Drop for Top {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.path).ok();
    }
}

#[test]
fn a_stray_trash_on_a_network_or_fuse_mount_is_still_one_of_the_users_trashes() {
    for file_system in ["fuse.sshfs", "fuse.rclone", "nfs4", "cifs"] {
        let top = Top::new(file_system);
        let trash = top.stray_trash();
        let table = top.mounted_as(file_system);
        let known = lookup::known(&table, &trash).unwrap();
        assert_eq!(known.path, trash);
        assert_eq!(
            known.original_of("a.txt".as_ref()),
            Some(top.path.join("a.txt"))
        );
        assert!(
            lookup::in_turn(&table)
                .into_iter()
                .any(|root| root.takes_nothing_new() && root.shown_path() == top.path),
            "{file_system}"
        );
        assert!(lookup::drive_tops(&table).contains(&top.path));
        assert!(matches!(
            table.place_for(&top.path.join("b.txt")),
            TrashPlace::NoTrashHere { .. }
        ));
    }
}

#[test]
fn a_trash_on_a_mount_the_listing_skips_is_not_known() {
    for file_system in ["fuse.gvfsd-fuse", "proc", "fuse.portal"] {
        let top = Top::new(file_system);
        let trash = top.stray_trash();
        let table = top.mounted_as(file_system);
        assert!(lookup::known(&table, &trash).is_none(), "{file_system}");
        assert!(!lookup::drive_tops(&table).contains(&top.path));
    }
}

#[test]
fn whatever_can_be_trashed_on_a_drive_is_in_a_trash_the_listing_reads() {
    let top = Top::new("vfat");
    let table = top.mounted_as("vfat");
    let place = table.place_for(&top.path.join("a.txt"));
    assert_eq!(
        place,
        TrashPlace::Drive {
            top: top.path.clone()
        }
    );
    let trash = top.stray_trash();
    assert!(lookup::known(&table, &trash).is_some());
}

#[test]
fn trashes_are_emptied_home_first_then_drives_then_leftovers() {
    let table = "\
22 1 259:2 / / rw - ext4 /dev/a rw
40 22 0:50 / /mnt/sshfs rw - fuse.sshfs x rw
41 22 8:1 / /run/media/me/Stick rw - vfat /dev/b rw
42 22 0:51 / /run/user/1000/doc rw - fuse.portal portal rw
";
    let table = MountTable::new(mounts(table), Path::new("/home/me/.local/share/Trash"));
    let order: Vec<(PathBuf, bool)> = lookup::in_turn(&table)
        .into_iter()
        .map(|root| (root.shown_path(), root.takes_nothing_new()))
        .collect();
    assert_eq!(order.len(), 3, "{order:?}");
    assert!(!order[0].1);
    assert_eq!(order[1], (PathBuf::from("/run/media/me/Stick"), false));
    assert_eq!(order[2], (PathBuf::from("/mnt/sshfs"), true));
}
