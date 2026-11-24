use std::path::PathBuf;

use super::memory::{AppMemory, Memory};
use super::picks;
use crate::util::file_chooser::{AskingApp, PickArgs, PickMode};

fn save_from(app: &str) -> PickArgs {
    PickArgs {
        mode: PickMode::Save,
        app: AskingApp {
            id: Some(app.into()),
            name: app.into(),
            icon: None,
        },
        folder: Some(PathBuf::from("/suggested")),
        ..PickArgs::default()
    }
}

fn remembering(app: &str, folder: &str) -> Memory {
    let mut memory = Memory::default();
    memory.remember_app(
        &format!("app:{app}"),
        AppMemory {
            folder: Some(PathBuf::from(folder)),
            ..AppMemory::default()
        },
    );
    memory
}

#[test]
fn the_folder_an_app_suggests_comes_before_the_one_it_last_used() {
    let memory = remembering("editor", "/last-used");
    let request = picks::request(save_from("editor")).unwrap();
    let folders = request.start_folders(&memory);
    assert_eq!(
        folders[..2],
        [PathBuf::from("/suggested"), PathBuf::from("/last-used")]
    );

    let mut with_file = save_from("editor");
    with_file.file = Some(PathBuf::from("/project/notes.txt"));
    let request = picks::request(with_file).unwrap();
    assert_eq!(request.start_folders(&memory)[0], PathBuf::from("/project"));
}
