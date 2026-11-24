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
    let Some(listed) = held_by_source(rustix::fs::flistxattr(source, &mut names))? else {
        return Ok(());
    };
    let mut value = vec![0; XATTR_BUFFER_BYTES];
    for name in names[..listed]
        .split(|byte| *byte == 0)
        .filter(|name| kept(name))
    {
        let mut with_nul = name.to_vec();
        with_nul.push(0);
        let name = CStr::from_bytes_with_nul(&with_nul).map_err(|_| Errno::INVAL)?;
        let Some(length) = held_by_source(rustix::fs::fgetxattr(source, name, &mut value))? else {
            continue;
        };
        rustix::fs::fsetxattr(
            target,
            name,
            &value[..length],
            rustix::fs::XattrFlags::empty(),
        )?;
    }
    Ok(())
}

fn held_by_source(read: Result<usize, Errno>) -> Result<Option<usize>, Errno> {
    match read {
        Ok(length) => Ok(Some(length)),
        Err(Errno::OPNOTSUPP | Errno::NODATA) => Ok(None),
        Err(error) => Err(error),
    }
}

fn kept(name: &[u8]) -> bool {
    KEPT_XATTR_PREFIXES
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_source_without_xattrs_has_nothing_to_copy_but_a_failed_read_is_a_problem() {
        assert_eq!(held_by_source(Ok(12)), Ok(Some(12)));
        assert_eq!(held_by_source(Err(Errno::OPNOTSUPP)), Ok(None));
        assert_eq!(held_by_source(Err(Errno::NOTSUP)), Ok(None));
        assert_eq!(held_by_source(Err(Errno::NODATA)), Ok(None));
        assert_eq!(held_by_source(Err(Errno::IO)), Err(Errno::IO));
        assert_eq!(held_by_source(Err(Errno::RANGE)), Err(Errno::RANGE));
    }
}
