use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::FileTypeExt;
use std::path::{Path, PathBuf};

use tokio::runtime::Handle;

use super::super::files::archive::compress::wire_args;
use super::super::files::trash::{LONGEST_NAME_BYTES, cut_to_fit};
use super::archive_calls::{EXITS_WITH_THE_CALL, answer_of, called};
use super::job::{Halt, ItemError, Phase, ProblemCode, Request};
use super::mounts::MountKind;
use super::plan;
use super::progress::Totals;
use super::staging::{keep_undoable, landed_numbered, settle_sources, staging_folder};
use super::tree_copy::Copier;
use super::walking::Folder;
use super::work::Work;
use super::worker::flushed;
use crate::mailbox::CmdError;
use crate::util::helper::Call;
use crate::util::wire_path::path_from_wire;

const ZIP_SUFFIX: &str = ".zip";
const SEVERAL_ITEMS_NAME: &str = "Archive";

pub(super) fn refuse_several_folders(request: &Request) -> Result<(), CmdError> {
    match one_folder(&request.sources) {
        Some(_) => Ok(()),
        None => Err(CmdError::bad_request(
            "sources: one or more items of one folder".into(),
        )),
    }
}

fn one_folder(sources: &[PathBuf]) -> Option<(PathBuf, Vec<OsString>)> {
    let folder = sources.first()?.parent()?;
    let names = sources
        .iter()
        .map(|source| match (source.parent(), source.file_name()) {
            (Some(parent), Some(name)) if parent == folder => Some(name.to_os_string()),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    Some((folder.to_path_buf(), names))
}

fn archive_name(names: &[OsString]) -> OsString {
    let stem = match names {
        [only] => only.as_os_str(),
        _ => OsStr::new(SEVERAL_ITEMS_NAME),
    };
    let room = LONGEST_NAME_BYTES - ZIP_SUFFIX.len();
    let mut name = cut_to_fit(stem.as_bytes(), room).to_vec();
    name.extend_from_slice(ZIP_SUFFIX.as_bytes());
    OsString::from_vec(name)
}

pub(super) fn compress_all(work: &Work) -> Result<(), Halt> {
    work.enter(Phase::Scanning);
    let totals = plan::scanned(work, None)?.totals();
    work.progress.set_totals(totals);
    let failures = work.failure_count();
    let Some((folder_path, names)) = one_folder(&work.request.sources) else {
        return Ok(());
    };
    let folder = match Folder::open(&folder_path) {
        Ok(folder) => folder,
        Err(error) => return work.noted(&folder_path, Err(ItemError::from(error))),
    };
    let name = archive_name(&names);
    let mut copier = Copier::new(work, MountKind::of(&folder_path));
    let staging = match staging_folder(&mut copier, &folder, &name) {
        Ok(staging) => staging,
        Err(error) => return work.noted(&folder_path, Err(error)),
    };
    let output = folder_path.join(&staging).join(&name);
    let mut landed = None;
    let placed = packed(work, totals, &folder_path, &names, &output).and_then(|packed| {
        if !packed {
            return Ok(());
        }
        let placing = folder
            .child(&staging)
            .map_err(ItemError::from)
            .and_then(|staging| landed_numbered(&mut copier, &staging, &name, &folder, &name));
        work.noted(&folder_path, placing.map(|placed| landed = placed))?;
        let synced = rustix::fs::fsync(&folder).map_err(ItemError::from);
        work.noted(&folder_path, synced)?;
        flushed(&copier, Some(&folder))
    });
    keep_undoable(&mut copier, &folder_path);
    let cleaned = copier.placer.clean_up();
    settle_sources(
        work,
        failures,
        landed.as_ref(),
        placed.and_then(|()| work.noted(&folder_path, cleaned)),
    )
}

fn packed(
    work: &Work,
    totals: Totals,
    folder: &Path,
    names: &[OsString],
    output: &Path,
) -> Result<bool, Halt> {
    work.enter(Phase::Running);
    let Some(runtime) = work.runtime.as_ref() else {
        work.problem(folder, ProblemCode::Failed, "No helper can run here".into());
        return Ok(false);
    };
    let args = wire_args(folder, names, output, totals.bytes);
    match called(runtime, "archives.compress", args, EXITS_WITH_THE_CALL) {
        Ok(call) => followed(work, runtime, call, folder, totals),
        Err(error) => {
            work.problem(folder, ProblemCode::Failed, error.to_string());
            Ok(false)
        }
    }
}

fn followed(
    work: &Work,
    runtime: &Handle,
    call: Call,
    folder: &Path,
    totals: Totals,
) -> Result<bool, Halt> {
    let answer = answer_of(work, runtime, call, |note| {
        let bytes = note.share_of(totals.bytes);
        work.progress.settle(Totals { items: 0, bytes });
    })?;
    match answer {
        Err(failure) if failure.code == "no_space" => Err(Halt::NoSpace),
        Err(failure) => {
            work.problem(folder, ProblemCode::Failed, failure.msg);
            Ok(false)
        }
        Ok(done) => {
            for skipped in done["skipped"].as_array().into_iter().flatten() {
                let path = path_from_wire(&skipped["path"]).unwrap_or_else(|| folder.to_path_buf());
                let msg = skipped["msg"].as_str().unwrap_or_default().to_string();
                work.problem(&path, left_out_as(&path), msg);
            }
            work.progress.settle(totals);
            Ok(true)
        }
    }
}

fn left_out_as(path: &Path) -> ProblemCode {
    let special = path.symlink_metadata().is_ok_and(|metadata| {
        let kind = metadata.file_type();
        kind.is_fifo() || kind.is_socket() || kind.is_char_device() || kind.is_block_device()
    });
    if special {
        ProblemCode::Special
    } else {
        ProblemCode::Failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_item_keeps_its_whole_name_and_several_are_an_archive() {
        assert_eq!(archive_name(&["notes.txt".into()]), "notes.txt.zip");
        assert_eq!(archive_name(&["photos".into()]), "photos.zip");
        assert_eq!(archive_name(&["a".into(), "b".into()]), "Archive.zip");
        let long = "x".repeat(LONGEST_NAME_BYTES);
        assert_eq!(archive_name(&[long.into()]).len(), LONGEST_NAME_BYTES);
    }

    #[test]
    fn only_items_of_one_folder_go_in_one_archive() {
        let same = [PathBuf::from("/a/x"), PathBuf::from("/a/y")];
        assert_eq!(
            one_folder(&same),
            Some((PathBuf::from("/a"), vec!["x".into(), "y".into()]))
        );
        assert_eq!(
            one_folder(&[PathBuf::from("/a/x"), PathBuf::from("/b/y")]),
            None
        );
        assert_eq!(one_folder(&[PathBuf::from("/")]), None);
    }

    #[test]
    fn a_pipe_left_out_is_special_and_a_plain_file_failed() {
        assert_eq!(left_out_as(Path::new("/dev/null")), ProblemCode::Special);
        assert_eq!(left_out_as(Path::new("/etc/hostname")), ProblemCode::Failed);
    }
}
