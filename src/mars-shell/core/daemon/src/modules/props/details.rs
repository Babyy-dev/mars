use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rustix::fs::{AtFlags, FileType, Statx, StatxFlags, StatxTimestamp};
use serde_json::{Value, json};

use super::ownership::Ownership;
use crate::modules::fileops::mounts::MountKind;
use crate::modules::files::trash::{self, Mount};
use crate::util::accounts::Accounts;

const PERMISSION_BITS: u32 = 0o7777;

pub(super) struct Reader {
    accounts: Accounts,
    mounts: Vec<Mount>,
    ownership: Ownership,
}

impl Reader {
    #[must_use]
    pub(super) fn now() -> Reader {
        Reader {
            accounts: Accounts::read(),
            mounts: trash::mount_table(),
            ownership: Ownership::of_this_user(),
        }
    }

    #[must_use]
    pub(super) fn answer(&self, paths: &[PathBuf]) -> Value {
        json!({"details": paths.iter().map(|path| self.entry(path)).collect::<Vec<_>>()})
    }

    fn entry(&self, path: &Path) -> Value {
        let statx = match rustix::fs::statx(
            rustix::fs::CWD,
            path,
            AtFlags::SYMLINK_NOFOLLOW,
            StatxFlags::BASIC_STATS | StatxFlags::BTIME,
        ) {
            Ok(statx) => statx,
            Err(errno) => return failure(path, &io::Error::from(errno)),
        };
        let is_link = FileType::from_raw_mode(u32::from(statx.stx_mode)) == FileType::Symlink;
        let mount = self.mount_of(path);
        json!({
            "path": path.to_string_lossy(),
            "owner": {"uid": statx.stx_uid, "name": self.accounts.user_name(statx.stx_uid)},
            "group": {"gid": statx.stx_gid, "name": self.accounts.group_name(statx.stx_gid)},
            "mode": format!("{:04o}", u32::from(statx.stx_mode) & PERMISSION_BITS),
            "type_bits": u32::from(statx.stx_mode) & !PERMISSION_BITS,
            "created": created(&statx),
            "accessed": millis(statx.stx_atime),
            "modified": millis(statx.stx_mtime),
            "changed": millis(statx.stx_ctime),
            "link_target": is_link.then(|| fs::read_link(path).ok()).flatten()
                .map(|target| target.to_string_lossy().into_owned()),
            "mount": mount.map(|mount| json!({
                "top": mount.top.to_string_lossy(),
                "fs": mount.file_system,
                "read_only": mount.read_only,
            })),
            "free": mount.and_then(free_on),
            "mine": self.ownership.owns(statx.stx_uid),
            "groups": self.groups(),
        })
    }

    fn groups(&self) -> Vec<Value> {
        self.ownership
            .groups()
            .map(|gid| json!({"gid": gid, "name": self.accounts.group_name(gid)}))
            .collect()
    }

    fn mount_of(&self, path: &Path) -> Option<&Mount> {
        let beside = path
            .parent()
            .and_then(|folder| fs::canonicalize(folder).ok())
            .zip(path.file_name())
            .map_or_else(|| path.to_path_buf(), |(folder, name)| folder.join(name));
        trash::mount_of(&self.mounts, &beside)
    }
}

fn failure(path: &Path, error: &io::Error) -> Value {
    let code = match error.kind() {
        io::ErrorKind::NotFound => "not_found",
        io::ErrorKind::PermissionDenied => "denied",
        _ => "failed",
    };
    json!({"path": path.to_string_lossy(), "error": code, "message": error.to_string()})
}

fn millis(time: StatxTimestamp) -> i64 {
    time.tv_sec * 1000 + i64::from(time.tv_nsec) / 1_000_000
}

fn created(statx: &Statx) -> Option<i64> {
    (statx.stx_mask & StatxFlags::BTIME.bits() != 0).then(|| millis(statx.stx_btime))
}

fn free_on(mount: &Mount) -> Option<u64> {
    if MountKind::from_file_system(&mount.file_system) != MountKind::Local {
        return None;
    }
    let stat = rustix::fs::statvfs(&mount.top).ok()?;
    Some(stat.f_bavail * stat.f_frsize)
}
