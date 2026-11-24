use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

use super::commands;
use crate::mailbox::CmdError;

const CASEFOLD_FOLDER: &str = "MARS_TEST_CASEFOLD_FOLDER";
const CASEFOLD_MOUNT: &str = r#"mount -t tmpfs -o casefold mars "$1" && mkdir "$1/folder" && chattr +F "$1/folder" || exit 77
MARS_TEST_CASEFOLD_FOLDER="$1/folder" exec "$2" --exact "$3" --test-threads 1"#;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let path = std::env::temp_dir().join(format!("mars-core-{name}-{}", std::process::id()));
        fs::remove_dir_all(&path).ok();
        fs::create_dir_all(&path).unwrap();
        Scratch(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn renamed(path: &Path, name: &str) -> Result<Value, CmdError> {
    commands::rename(&json!({"path": path, "name": name}))
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn an_entry_renamed_to_its_own_name_stays_and_a_gone_one_fails() {
    let scratch = Scratch::new("rename-itself");
    let path = scratch.0.join("Foo");
    fs::write(&path, "foo").unwrap();
    assert_eq!(
        renamed(&path, "Foo").unwrap()["path"],
        path.to_string_lossy().as_ref()
    );
    assert_eq!(names(&scratch.0), ["Foo"]);
    let gone = renamed(&scratch.0.join("gone"), "gone").unwrap_err();
    assert_eq!(gone.code, "failed");
}

#[test]
fn a_hard_link_under_the_new_name_is_kept_and_the_entry_keeps_its_name() {
    let scratch = Scratch::new("rename-linked");
    let path = scratch.0.join("Foo");
    fs::write(&path, "foo").unwrap();
    fs::hard_link(&path, scratch.0.join("foo")).unwrap();
    assert_eq!(renamed(&path, "foo").unwrap_err().code, "exists");
    assert_eq!(names(&scratch.0), ["Foo", "foo"]);
}

#[test]
fn an_entry_that_cannot_go_back_names_where_it_was_left() {
    let scratch = Scratch::new("rename-left-hidden");
    let hidden = scratch.0.join(".mars-rename-0");
    let path = scratch.0.join("foo");
    fs::write(&hidden, "ours").unwrap();
    fs::write(&path, "theirs").unwrap();
    let error = commands::put_back(&hidden, &path).unwrap_err();
    assert!(matches!(&error, commands::RenameError::LeftHidden(left) if *left == hidden));
    assert!(error.to_string().contains(&*hidden.to_string_lossy()));
    assert_eq!(fs::read_to_string(&path).unwrap(), "theirs");
    assert_eq!(fs::read_to_string(&hidden).unwrap(), "ours");
}

#[test]
fn a_case_only_rename_on_a_case_insensitive_folder_changes_the_name() {
    if let Ok(folder) = std::env::var(CASEFOLD_FOLDER) {
        rename_case_only(Path::new(&folder));
        return;
    }
    let scratch = Scratch::new("rename-casefold");
    let test = format!(
        "{}::a_case_only_rename_on_a_case_insensitive_folder_changes_the_name",
        module_path!().split_once("::").unwrap().1
    );
    let Ok(ran) = Command::new("unshare")
        .args(["-rm", "sh", "-c", CASEFOLD_MOUNT, "sh"])
        .arg(&scratch.0)
        .arg(std::env::current_exe().unwrap())
        .arg(&test)
        .output()
    else {
        eprintln!("no unshare here, skipped");
        return;
    };
    let told = String::from_utf8_lossy(&ran.stdout);
    if ran.status.success() {
        assert!(told.contains("1 passed"), "{told}");
    } else if ran.status.code() == Some(101) {
        panic!("{told}{}", String::from_utf8_lossy(&ran.stderr));
    } else {
        eprintln!("no case-insensitive tmpfs here, skipped");
    }
}

fn rename_case_only(folder: &Path) {
    fs::write(folder.join("Foo"), "foo").unwrap();
    assert!(folder.join("FOO").exists(), "the folder ignores case");
    assert_eq!(
        renamed(&folder.join("Foo"), "foo").unwrap()["path"],
        folder.join("foo").to_string_lossy().as_ref()
    );
    assert_eq!(names(folder), ["foo"]);
    fs::write(folder.join("Bar"), "bar").unwrap();
    assert_eq!(
        renamed(&folder.join("foo"), "BAR").unwrap_err().code,
        "exists"
    );
    assert_eq!(names(folder), ["Bar", "foo"]);
}
