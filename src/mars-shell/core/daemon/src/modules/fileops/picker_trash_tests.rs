use std::fs;

use super::super::files::trash::TrashPlace;
use super::job::{JobId, JobKind, ProblemCode};
use super::tests::Scratch;
use super::undo::{Removal, UndoBook, UndoPlan, Undoable};
use super::undo_tests::{noted_trashing_into, problems, request, undoable};
use super::worker;

const PICKER: &str = "picker-1";

#[test]
fn a_picker_trash_where_there_is_no_trash_keeps_the_file_and_offers_only_delete_forever() {
    let root = Scratch::new("picker-no-trash-here");
    let path = root.join("Report.pdf");
    fs::write(&path, "draft").unwrap();
    let mut trashing = request(JobKind::Trash, vec![path.clone()], None);
    trashing.window = Some(PICKER.into());

    let notes = noted_trashing_into(
        Some(TrashPlace::NoTrashHere {
            why: "network places have no Trash here",
        }),
        trashing,
        None,
        worker::run,
    );

    assert_eq!(
        problems(&notes),
        vec![(ProblemCode::NoTrashHere, path.clone())]
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "draft");
    let items = undoable(notes);
    assert!(matches!(
        items.as_slice(),
        [Undoable::Forever {
            removal: Removal::Whole(_),
            ..
        }]
    ));
    let now = tokio::time::Instant::now();
    let mut book = UndoBook::default();
    book.keep(
        JobId(1),
        Some(PICKER.into()),
        UndoPlan {
            undoes: Some(JobKind::Trash),
            items,
        },
        now,
    );
    assert_eq!(book.token_of(JobId(1), now), None);
    assert_eq!(book.latest_of(PICKER, now), None);
    let (forever, count) = book.forever_of(JobId(1), now).unwrap();
    assert_eq!(count, 1);
    let forever = forever.to_string();
    assert!(book.take(&forever, Some("files-1-1"), now).is_none());
    assert!(book.take(&forever, Some(PICKER), now).is_some());
}
