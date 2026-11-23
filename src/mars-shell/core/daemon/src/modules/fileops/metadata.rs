use std::ffi::{CStr, OsStr};
use std::os::fd::BorrowedFd;

use rustix::fs::{AtFlags, Mode, Stat, Timespec, Timestamps};
use rustix::io::Errno;

use super::walking::Folder;

const KEPT_MODE_BITS: u32 = 0o1777;
const KEPT_XATTR_PREFIXES: &[&[u8]] = &[b"user.", b"system.posix_acl_"];
const XATTR_BUFFER_BYTES: usize = 64 * 1024;

#[must_use]
fn timestamps(stat: &Stat) -> Timestamps {
    Timestamps {
        last_access: Timespec {
            tv_sec: stat.st_atime,
            tv_nsec: stat.st_atime_nsec.try_into().unwrap_or_default(),
        },
        last_modification: Timespec {
            tv_sec: stat.st_mtime,
            tv_nsec: stat.st_mtime_nsec.try_into().unwrap_or_default(),
        },
    }
}

pub(super) fn copy_metadata(
    source: BorrowedFd<'_>,
    stat: &Stat,
    target: BorrowedFd<'_>,
) -> Result<(), Errno> {
    let outcomes = [
        copy_xattrs(source, target),
        rustix::fs::fchmod(target, Mode::from_raw_mode(stat.st_mode & KEPT_MODE_BITS)),
        rustix::fs::futimens(target, &timestamps(stat)),
    ];
    outcomes
        .into_iter()
        .find_map(Result::err)
        .map_or(Ok(()), Err)
}

pub(super) fn copy_link_times(folder: &Folder, name: &OsStr, stat: &Stat) -> Result<(), Errno> {
    rustix::fs::utimensat(folder, name, &timestamps(stat), AtFlags::SYMLINK_NOFOLLOW)
}

fn copy_xattrs(source: BorrowedFd<'_>, target: BorrowedFd<'_>) -> Result<(), Errno> {
    let mut names = vec![0; XATTR_BUFFER_BYTES];
    let listed = rustix::fs::flistxattr(source, &mut names)?;
    let mut value = vec![0; XATTR_BUFFER_BYTES];
    for name in names[..listed]
        .split(|byte| *byte == 0)
        .filter(|name| kept(name))
    {
        let mut with_nul = name.to_vec();
        with_nul.push(0);
        let name = CStr::from_bytes_with_nul(&with_nul).map_err(|_| Errno::INVAL)?;
        let length = rustix::fs::fgetxattr(source, name, &mut value)?;
        rustix::fs::fsetxattr(
            target,
            name,
            &value[..length],
            rustix::fs::XattrFlags::empty(),
        )?;
    }
    Ok(())
}

fn kept(name: &[u8]) -> bool {
    KEPT_XATTR_PREFIXES
        .iter()
        .any(|prefix| name.starts_with(prefix))
}
