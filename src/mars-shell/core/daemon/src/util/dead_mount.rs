use std::io;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use rustix::io::FdFlags;
use rustix::net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags};

const LEAVING_LIMIT: Duration = Duration::from_secs(2);

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

pub(crate) struct DeadMount {
    pub path: PathBuf,
    fuse: Option<OwnedFd>,
    abort: Option<PathBuf>,
    _alone: MutexGuard<'static, ()>,
}

impl DeadMount {
    pub(crate) fn new(path: &Path) -> io::Result<DeadMount> {
        let alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(path)?;
        let mount_point = std::fs::canonicalize(path)?;
        let (ours, theirs) = UnixStream::pair()?;
        rustix::io::fcntl_setfd(&theirs, FdFlags::empty())?;
        let status = Command::new("fusermount3")
            .args(["-o", "fsname=mars-dead,subtype=marsdead", "--"])
            .arg(path)
            .env("_FUSE_COMMFD", theirs.as_raw_fd().to_string())
            .status()?;
        drop(theirs);
        if !status.success() {
            return Err(io::Error::other(format!("fusermount3: {status}")));
        }
        let fuse = received_fd(&ours)?;
        Ok(DeadMount {
            path: path.to_path_buf(),
            fuse: Some(fuse),
            abort: abort_file(&mount_point),
            _alone: alone,
        })
    }

    #[must_use]
    pub(crate) fn stuck_after_leaving(mut self) -> usize {
        self.leave();
        threads_stuck_in_the_kernel()
    }

    fn leave(&mut self) {
        let Some(fuse) = self.fuse.take() else {
            return;
        };
        if let Some(abort) = &self.abort {
            let _aborted_or_gone = std::fs::write(abort, "1");
        }
        drop(fuse);
        let _unmounted_or_already_gone = Command::new("fusermount3")
            .args(["-u", "-z", "--"])
            .arg(&self.path)
            .status();
        let until = Instant::now() + LEAVING_LIMIT;
        while threads_stuck_in_the_kernel() > 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for DeadMount {
    fn drop(&mut self) {
        self.leave();
    }
}

fn received_fd(socket: &UnixStream) -> io::Result<OwnedFd> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut ancillary = RecvAncillaryBuffer::new(&mut space);
    let mut byte = [0_u8; 1];
    rustix::net::recvmsg(
        socket.as_fd(),
        &mut [io::IoSliceMut::new(&mut byte)],
        &mut ancillary,
        RecvFlags::CMSG_CLOEXEC,
    )?;
    for message in ancillary.drain() {
        if let RecvAncillaryMessage::ScmRights(mut fds) = message
            && let Some(fd) = fds.next()
        {
            return Ok(fd);
        }
    }
    Err(io::Error::other("fusermount3 sent no fd"))
}

#[must_use]
fn abort_file(mount_point: &Path) -> Option<PathBuf> {
    let mounts = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
    let wanted = mount_point.to_str()?;
    let device = mounts
        .lines()
        .filter_map(|line| dead_mount_device(line, wanted))
        .next_back()?;
    let (_, minor) = device.split_once(':')?;
    Some(
        Path::new("/sys/fs/fuse/connections")
            .join(minor)
            .join("abort"),
    )
}

fn dead_mount_device<'a>(line: &'a str, wanted: &str) -> Option<&'a str> {
    let (mount, about) = line.split_once(" - ")?;
    let mut fields = mount.split(' ').skip(2);
    let device = fields.next()?;
    let at = fields.nth(1)?;
    let kind = about.split(' ').next()?;
    (at == wanted && kind == "fuse.marsdead").then_some(device)
}

#[must_use]
pub(crate) fn threads_stuck_in_the_kernel() -> usize {
    std::fs::read_dir("/proc/self/task")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|task| {
            let read = |name| std::fs::read_to_string(task.path().join(name)).unwrap_or_default();
            let waiting = read("stat")
                .rsplit_once(") ")
                .is_some_and(|(_, rest)| rest.starts_with('D'));
            waiting && read("wchan").contains("fuse")
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_reading_a_dead_mount_counts_as_stuck_until_the_mount_goes() {
        let folder = std::env::temp_dir().join(format!("mars-core-stuck-{}", std::process::id()));
        let Ok(mount) = DeadMount::new(&folder) else {
            eprintln!("no FUSE here, skipped");
            return;
        };
        let path = mount.path.clone();
        let reader = std::thread::spawn(move || std::fs::metadata(path.join("a")).is_err());
        let until = Instant::now() + Duration::from_secs(2);
        while threads_stuck_in_the_kernel() == 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(threads_stuck_in_the_kernel() >= 1);
        drop(mount);
        assert!(reader.join().unwrap());
        std::fs::remove_dir(&folder).ok();
    }
}
