use std::fs;

use serde_json::json;

use super::commands;
use super::tests::Scratch;

fn made_name(args: &serde_json::Value) -> String {
    let made = commands::new_file(args).unwrap();
    made.path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

#[test]
fn an_unnamed_new_file_is_a_numbered_empty_text_file() {
    let root = Scratch::new("new-file-unnamed");
    let args = json!({"folder": *root});
    assert_eq!(made_name(&args), "New text file.txt");
    assert_eq!(made_name(&args), "New text file 2.txt");
    assert_eq!(made_name(&args), "New text file 3.txt");
    assert!(
        fs::read(root.join("New text file 2.txt"))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn an_unnamed_file_from_a_template_takes_the_template_name_and_contents() {
    let root = Scratch::new("new-file-template");
    let templates = root.dir("Templates");
    let into = root.dir("Work");
    fs::write(templates.join("Budget.tar.gz"), "packed").unwrap();
    let args = json!({"folder": into, "template": templates.join("Budget.tar.gz")});
    assert_eq!(made_name(&args), "Budget.tar.gz");
    assert_eq!(made_name(&args), "Budget 2.tar.gz");
    assert_eq!(fs::read(into.join("Budget 2.tar.gz")).unwrap(), b"packed");
}

#[test]
fn a_named_new_file_never_takes_a_name_already_there() {
    let root = Scratch::new("new-file-named");
    fs::write(root.join("notes.txt"), "kept").unwrap();
    let refused = commands::new_file(&json!({"folder": *root, "name": "notes.txt"}));
    assert_eq!(refused.err().map(|error| error.code), Some("exists"));
    assert_eq!(fs::read(root.join("notes.txt")).unwrap(), b"kept");
}

#[test]
fn a_file_from_an_executable_template_stays_executable() {
    use std::os::unix::fs::PermissionsExt;
    let root = Scratch::new("new-file-executable");
    let templates = root.dir("Templates");
    let script = templates.join("script.sh");
    fs::write(&script, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o750)).unwrap();
    let made = commands::new_file(&json!({"folder": *root, "template": script})).unwrap();
    let mode = fs::metadata(made.path).unwrap().permissions().mode();
    assert_eq!(mode & 0o100, 0o100);
    assert_eq!(mode & 0o002, 0);
}

#[test]
fn unnamed_new_folders_are_numbered() {
    let root = Scratch::new("new-folder-unnamed");
    let args = json!({"folder": *root});
    let names: Vec<String> = (0..3)
        .map(|_| commands::new_folder(&args).unwrap().path)
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["New folder", "New folder 2", "New folder 3"]);
}

#[test]
fn a_template_that_cannot_be_read_makes_nothing() {
    let root = Scratch::new("new-file-unreadable");
    let into = root.dir("Work");
    let refused = commands::new_file(&json!({"folder": into, "template": root.join("Gone.txt")}));
    assert_eq!(refused.err().map(|error| error.code), Some("failed"));
    assert_eq!(fs::read_dir(&into).unwrap().count(), 0);
}

#[test]
fn a_folder_given_as_a_template_leaves_no_half_made_file() {
    let root = Scratch::new("new-file-folder-template");
    let templates = root.dir("Templates");
    let into = root.dir("Work");
    let refused = commands::new_file(&json!({"folder": into, "template": templates}));
    assert_eq!(refused.err().map(|error| error.code), Some("failed"));
    assert_eq!(fs::read_dir(&into).unwrap().count(), 0);
}
