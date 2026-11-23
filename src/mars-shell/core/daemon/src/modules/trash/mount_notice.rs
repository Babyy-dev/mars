use std::io;
use std::os::fd::OwnedFd;

use rustix::fs::{Mode, OFlags};
use tokio::io::Interest;
use tokio::io::unix::AsyncFd;

use super::super::files::trash::MOUNT_TABLE;

pub(super) struct MountNotice {
    fd: AsyncFd<OwnedFd>,
}

impl MountNotice {
    pub(super) fn open() -> io::Result<MountNotice> {
        let fd = rustix::fs::open(
            MOUNT_TABLE,
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK,
            Mode::empty(),
        )?;
        // SAFETY: the OwnedFd moves into the AsyncFd, which keeps it open while registered.
        let fd = unsafe { AsyncFd::register_with_interest(fd, Interest::PRIORITY)? };
        Ok(MountNotice { fd })
    }

    pub(super) async fn changed(&self) -> io::Result<()> {
        let mut guard = self.fd.ready(Interest::PRIORITY).await?;
        guard.clear_ready();
        Ok(())
    }
}
