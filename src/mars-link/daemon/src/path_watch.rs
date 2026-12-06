use std::io;
use std::mem::MaybeUninit;
use std::os::fd::OwnedFd;
use std::path::Path;

use rustix::fs::inotify;
use rustix::io::Errno;
use tokio::io::unix::AsyncFd;

use crate::readable_fd::readable_fd;

const EVENTS_BUFFER_LEN: usize = 4096;

pub(crate) struct PathWatch {
    events: AsyncFd<OwnedFd>,
}

impl PathWatch {
    pub(crate) fn on(path: &Path, changes: inotify::WatchFlags) -> io::Result<Self> {
        let events = readable_fd(inotify::init(
            inotify::CreateFlags::CLOEXEC | inotify::CreateFlags::NONBLOCK,
        )?)?;
        inotify::add_watch(events.get_ref(), path, changes)?;
        Ok(Self { events })
    }

    pub(crate) async fn changed(&self) -> io::Result<()> {
        let mut guard = self.events.readable().await?;
        let drained = drain(guard.get_inner());
        guard.clear_ready();
        drained
    }
}

fn drain(events: &OwnedFd) -> io::Result<()> {
    let mut buffer = [MaybeUninit::<u8>::uninit(); EVENTS_BUFFER_LEN];
    let mut reader = inotify::Reader::new(events, &mut buffer);
    loop {
        match reader.next() {
            Ok(event) if event.events().contains(inotify::ReadFlags::IGNORED) => {
                return Err(io::Error::new(io::ErrorKind::NotFound, "the watch ended"));
            }
            Ok(_) | Err(Errno::INTR) => {}
            Err(Errno::AGAIN) => return Ok(()),
            Err(error) => return Err(error.into()),
        }
    }
}
