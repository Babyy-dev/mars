use std::io;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};

use rustix::fs::{Mode, OFlags};
use tokio::io::Interest;
use tokio::io::unix::AsyncFd;

use crate::util::inotify::{Inotify, Watch};
use crate::util::state_file_watch::StateFileWatch;

const REARM_READ_BYTES: usize = 64;

pub(super) enum ProfileWatch {
    Priority(AsyncFd<OwnedFd>),
    RecordedFile(Inotify),
    KeptFile(StateFileWatch),
}

impl ProfileWatch {
    pub(super) fn open(path: &Path) -> io::Result<ProfileWatch> {
        let fd = rustix::fs::open(
            path,
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK,
            Mode::empty(),
        )?;
        rearm_ignoring_errors(&fd);
        // SAFETY: the OwnedFd moves into the AsyncFd, which keeps it open while registered.
        if let Ok(priority) = unsafe { AsyncFd::register_with_interest(fd, Interest::PRIORITY) } {
            return Ok(ProfileWatch::Priority(priority));
        }
        let inotify = Inotify::new()?;
        inotify.add(path, Watch::CLOSE_WRITE | Watch::MODIFY)?;
        Ok(ProfileWatch::RecordedFile(inotify))
    }

    pub(super) fn of_kept_file(folder: PathBuf, file: &'static str) -> io::Result<ProfileWatch> {
        StateFileWatch::new(folder, file).map(ProfileWatch::KeptFile)
    }

    pub(super) async fn changed(&mut self) -> io::Result<()> {
        match self {
            ProfileWatch::Priority(fd) => {
                let mut guard = fd.ready(Interest::PRIORITY).await?;
                rearm_ignoring_errors(guard.get_inner());
                guard.clear_ready();
                Ok(())
            }
            ProfileWatch::RecordedFile(inotify) => inotify.events().await.map(drop),
            ProfileWatch::KeptFile(kept) => kept.changed().await,
        }
    }
}

fn rearm_ignoring_errors(fd: &OwnedFd) {
    let mut buf = [0u8; REARM_READ_BYTES];
    rustix::io::pread(fd, &mut buf, 0).ok();
}
