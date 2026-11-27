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

use crate::util::fuse_holder::FuseHolder;

const LEAVING_LIMIT: Duration = Duration::from_secs(2);
const CONNECTIONS: &str = "/sys/fs/fuse/connections";

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

pub(crate) struct DeadMount {
    pub path: PathBuf,
    mount_point: PathBuf,
    device: Option<String>,
    holder: Option<FuseHolder>,
    left: bool,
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
        let mut mount = DeadMount {
            path: path.to_path_buf(),
            device: dead_mount_device(&mount_point),
            mount_point,
            holder: None,
            left: false,
            _alone: alone,
        };
        mount.holder = Some(FuseHolder::start(fuse)?);
        Ok(mount)
    }

    #[must_use]
    pub(crate) fn stuck_threads(&self) -> usize {
        self.holder
            .as_ref()
            .map_or(0, FuseHolder::held_threads_of_this_process)
    }

    #[must_use]
    pub(crate) fn stuck_after_leaving(mut self) -> usize {
        self.leave()
    }

    fn leave(&mut self) -> usize {
        if std::mem::replace(&mut self.left, true) {
            return 0;
        }
        let connection = self.still_mounted_connection();
        if let Some(connection) = &connection {
            let _aborted_or_gone = std::fs::write(connection.join("abort"), "1");
        }
        if let Some(holder) = self.holder.take() {
            holder.stop();
        }
        let stuck = connection.as_deref().map_or(0, waiting_after_abort);
        if connection.is_some() {
            let _unmounted_or_already_gone = Command::new("fusermount3")
                .args(["-u", "-z", "--"])
                .arg(&self.mount_point)
                .status();
        }
        stuck
    }

    fn still_mounted_connection(&self) -> Option<PathBuf> {
        let device = dead_mount_device(&self.mount_point)?;
        if self.device.as_ref() != Some(&device) {
            return None;
        }
        let (_, minor) = device.split_once(':')?;
        Some(Path::new(CONNECTIONS).join(minor))
    }
}

fn waiting_after_abort(connection: &Path) -> usize {
    let waiting = || {
        std::fs::read_to_string(connection.join("waiting"))
            .ok()
            .and_then(|count| count.trim().parse().ok())
            .unwrap_or(0)
    };
    let until = Instant::now() + LEAVING_LIMIT;
    while waiting() > 0 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    waiting()
}

impl Drop for DeadMount {
    fn drop(&mut self) {
        let _stuck_after_leaving = self.leave();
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
fn dead_mount_device(mount_point: &Path) -> Option<String> {
    let mounts = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
    let wanted = mount_point.to_str()?;
    mounts
        .lines()
        .filter_map(|line| dead_mount_device_in(line, wanted))
        .next_back()
        .map(str::to_owned)
}

fn dead_mount_device_in<'a>(line: &'a str, wanted: &str) -> Option<&'a str> {
    let (mount, about) = line.split_once(" - ")?;
    let mut fields = mount.split(' ').skip(2);
    let device = fields.next()?;
    let at = fields.nth(1)?;
    let kind = about.split(' ').next()?;
    (at == wanted && kind == "fuse.marsdead").then_some(device)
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
        while mount.stuck_threads() == 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(mount.stuck_threads(), 1);
        assert_eq!(mount.stuck_after_leaving(), 0);
        assert!(reader.join().unwrap());
        std::fs::remove_dir(&folder).ok();
    }

    #[test]
    fn a_process_outside_this_one_is_answered_at_once_and_never_counted() {
        let folder =
            std::env::temp_dir().join(format!("mars-core-outsider-{}", std::process::id()));
        let Ok(mount) = DeadMount::new(&folder) else {
            eprintln!("no FUSE here, skipped");
            return;
        };
        let answered = folder.with_extension("answered");
        std::fs::remove_file(&answered).ok();
        Command::new("sh")
            .arg("-c")
            .arg("(sleep 0.3; stat -- \"$0/a\" >/dev/null 2>&1; echo $? > \"$1\") &")
            .arg(&mount.path)
            .arg(&answered)
            .status()
            .unwrap();
        let until = Instant::now() + Duration::from_secs(3);
        while !answered.exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        let failed_before_leaving = std::fs::read_to_string(&answered).unwrap_or_default();
        assert_eq!(mount.stuck_threads(), 0);
        assert_eq!(mount.stuck_after_leaving(), 0);
        assert_eq!(failed_before_leaving.trim(), "1");
        std::fs::remove_file(&answered).ok();
        std::fs::remove_dir(&folder).ok();
    }
}
