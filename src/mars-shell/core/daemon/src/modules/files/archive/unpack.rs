use std::fs;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use super::super::mime::MimeDb;
use super::path::{Inside, split};
use super::unlocked::Identity;
use crate::mailbox::CmdError;
use crate::options::{Options, Profile};
use crate::util::helper::{Helper, HelperError, wire_path};
use crate::util::xdg;

const EXITS_WITH_THE_CALL: Duration = Duration::ZERO;
const PRIVATE: u32 = 0o700;
const FILE_SYSTEM_LIMIT: Duration = Duration::from_secs(2);
const WRITE_BITS: u32 = 0o222;
pub(crate) const MOST_UNPACKED_PER_ARCHIVE_BYTE: u64 = 1_000;

#[must_use]
pub(crate) fn copies_root(opts: &Options) -> PathBuf {
    match opts.profile {
        Profile::Live => xdg::runtime().join("mars"),
        _ => opts.dir.clone(),
    }
    .join("files/archives")
}

fn copy_folder_of(copies: &Path, archive: &Path) -> std::io::Result<PathBuf> {
    Identity::of_file(archive).map(|identity| copies.join(identity.to_string()))
}

pub(crate) fn limit_for(archive: &Path, declared: u64) -> u64 {
    let size = fs::metadata(archive).map_or(0, |meta| meta.len());
    size.saturating_mul(MOST_UNPACKED_PER_ARCHIVE_BYTE)
        .max(declared)
}

struct Planned {
    inside: Inside,
    folder: PathBuf,
    target: PathBuf,
}

fn planned(path: &Path, mime: &MimeDb, copies: &Path) -> Result<Planned, CmdError> {
    let inside = split(path, mime)
        .filter(|inside| !inside.inner.is_empty())
        .ok_or_else(|| {
            CmdError::not_found(format!("{} isn't inside an archive", path.display()))
        })?;
    let folder = copy_folder_of(copies, &inside.archive)
        .map_err(|error| CmdError::not_found(error.to_string()))?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE)
        .create(&folder)
        .map_err(|error| CmdError::new("failed", error.to_string()))?;
    let target = folder.join(&inside.inner);
    Ok(Planned {
        inside,
        folder,
        target,
    })
}

pub(crate) struct Unpacking {
    pub path: PathBuf,
    pub copies: PathBuf,
    pub password: Option<String>,
    pub most: Option<u64>,
}

pub(crate) async fn unpacked(asked: Unpacking, mime: Arc<MimeDb>) -> Result<Value, CmdError> {
    let Unpacking {
        path,
        copies,
        password,
        most,
    } = asked;
    let planning = tokio::task::spawn_blocking(move || planned(&path, &mime, &copies));
    let plan = tokio::time::timeout(FILE_SYSTEM_LIMIT, planning)
        .await
        .map_err(|_| CmdError::unavailable("That place didn't answer in time".into()))?
        .map_err(|error| CmdError::new("failed", error.to_string()))??;
    if plan.target.symlink_metadata().is_ok() {
        return Ok(json!({"path": plan.target.to_string_lossy()}));
    }
    let args = json!({
        "archive": wire_path(&plan.inside.archive),
        "into": wire_path(&plan.folder),
        "picks": [plan.inside.inner],
        "limit": most.unwrap_or_else(|| limit_for(&plan.inside.archive, 0)),
        "password": password,
    });
    let extracted = match Helper::spawn(EXITS_WITH_THE_CALL)
        .and_then(|helper| helper.call("archives.extract", args))
    {
        Ok(call) => call.answer().await,
        Err(error) => Err(error),
    };
    if let Err(error) = extracted {
        let partial = plan.target.clone();
        tokio::task::spawn_blocking(move || remove_partial(&partial))
            .await
            .map_err(|error| CmdError::new("failed", error.to_string()))?;
        return Err(match (&error, most) {
            (HelperError::Failed(failure), Some(_)) if failure.code == "bomb" => {
                CmdError::new("too_big", "This file is too big to preview".to_string())
            }
            _ => failed(&error),
        });
    }
    let target = plan.target.clone();
    tokio::task::spawn_blocking(move || read_only(&target))
        .await
        .map_err(|error| CmdError::new("failed", error.to_string()))?;
    Ok(json!({"path": plan.target.to_string_lossy()}))
}

fn remove_partial(path: &Path) {
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => log::debug!("files: partial {} stays: {error}", path.display()),
    }
}

fn read_only(path: &Path) {
    let Ok(meta) = path.symlink_metadata() else {
        return;
    };
    if meta.is_file() {
        let mode = meta.permissions().mode() & !WRITE_BITS;
        if let Err(error) = fs::set_permissions(path, fs::Permissions::from_mode(mode)) {
            log::debug!("files: {} stays writable: {error}", path.display());
        }
    }
}

fn failed(error: &HelperError) -> CmdError {
    match error {
        HelperError::Failed(failure) => {
            let code = match failure.code.as_str() {
                "encrypted" => "encrypted",
                "bomb" => "bomb",
                _ => "failed",
            };
            CmdError::new(code, failure.msg.clone())
        }
        other => CmdError::new("failed", other.to_string()),
    }
}

pub(crate) fn forget_copies(copies: &Path, archive: &Path) {
    let Ok(folder) = copy_folder_of(copies, archive) else {
        return;
    };
    match fs::remove_dir_all(&folder) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => log::debug!("files: {} stays: {error}", folder.display()),
    }
}
