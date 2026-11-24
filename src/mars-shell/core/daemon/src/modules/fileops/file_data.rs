use std::os::fd::BorrowedFd;

use rustix::fs::{SeekFrom, Stat};
use rustix::io::Errno;

use super::job::ItemError;
use super::walking;
use super::work::Work;

const COPY_STEP: u64 = 8 << 20;
const BUFFER_BYTES: usize = 1 << 20;
const SYNC_EVERY: u64 = 256 << 20;
const BLOCK_BYTES: u64 = 512;

#[derive(Clone, Copy, Debug)]
pub(super) struct DataPath {
    pub keeps_holes: bool,
    pub syncs_as_it_goes: bool,
}

struct Copy<'work> {
    source: BorrowedFd<'work>,
    target: BorrowedFd<'work>,
    work: &'work Work,
    unsynced: Option<u64>,
    size: u64,
}

pub(super) fn copy_data(
    source: BorrowedFd<'_>,
    stat: &Stat,
    target: BorrowedFd<'_>,
    path: DataPath,
    work: &Work,
) -> Result<(), ItemError> {
    let size = walking::size_of(stat);
    if rustix::fs::ioctl_ficlone(target, source).is_ok() {
        work.progress.add_bytes(size);
        return Ok(());
    }
    let mut copy = Copy {
        source,
        target,
        work,
        unsynced: path.syncs_as_it_goes.then_some(0),
        size,
    };
    let allocated = u64::try_from(stat.st_blocks).unwrap_or_default() * BLOCK_BYTES;
    if path.keeps_holes && allocated < size {
        return copy.sparse();
    }
    copy.range(0, None)
}

impl Copy<'_> {
    fn sparse(&mut self) -> Result<(), ItemError> {
        let size = self.size;
        let mut offset = 0;
        while offset < size {
            let data = match rustix::fs::seek(self.source, SeekFrom::Data(offset)) {
                Ok(data) => data,
                Err(Errno::NXIO) => break,
                Err(error) => return Err(error.into()),
            };
            let hole = rustix::fs::seek(self.source, SeekFrom::Hole(data))?;
            self.work.progress.add_bytes(data - offset);
            self.range(data, Some(hole))?;
            offset = hole;
        }
        self.work.progress.add_bytes(size.saturating_sub(offset));
        rustix::fs::ftruncate(self.target, size)?;
        Ok(())
    }

    fn range(&mut self, start: u64, end: Option<u64>) -> Result<(), ItemError> {
        let mut at = start;
        loop {
            self.work.checkpoint()?;
            let step = end.map_or(COPY_STEP, |end| (end - at).min(COPY_STEP));
            if step == 0 {
                return Ok(());
            }
            let mut read_at = at;
            let mut write_at = at;
            let step = usize::try_from(step).unwrap_or(BUFFER_BYTES);
            match rustix::fs::copy_file_range(
                self.source,
                Some(&mut read_at),
                self.target,
                Some(&mut write_at),
                step,
            ) {
                Ok(0) if self.reached_the_end(at) => return Ok(()),
                Ok(0) | Err(Errno::XDEV | Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP) => {
                    return self.read_write(at, end);
                }
                Ok(copied) => {
                    at = write_at;
                    self.wrote(copied as u64)?;
                }
                Err(error) => return Err(error.into()),
            }
        }
    }

    fn reached_the_end(&self, at: u64) -> bool {
        at > 0 && at >= self.size
    }

    fn read_write(&mut self, start: u64, end: Option<u64>) -> Result<(), ItemError> {
        let mut buffer = vec![0; BUFFER_BYTES];
        let mut at = start;
        loop {
            self.work.checkpoint()?;
            let want = end.map_or(BUFFER_BYTES, |end| {
                usize::try_from(end - at).map_or(BUFFER_BYTES, |left| left.min(BUFFER_BYTES))
            });
            if want == 0 {
                return Ok(());
            }
            let read = rustix::io::pread(self.source, &mut buffer[..want], at)?;
            if read == 0 {
                return Ok(());
            }
            write_all_at(self.target, &buffer[..read], at)?;
            at += read as u64;
            self.wrote(read as u64)?;
        }
    }

    fn wrote(&mut self, bytes: u64) -> Result<(), Errno> {
        self.work.progress.add_bytes(bytes);
        let Some(unsynced) = self.unsynced.as_mut() else {
            return Ok(());
        };
        *unsynced += bytes;
        if *unsynced >= SYNC_EVERY {
            *unsynced = 0;
            rustix::fs::fdatasync(self.target)?;
        }
        Ok(())
    }
}

fn write_all_at(target: BorrowedFd<'_>, mut bytes: &[u8], mut at: u64) -> Result<(), Errno> {
    while !bytes.is_empty() {
        let written = rustix::io::pwrite(target, bytes, at)?;
        if written == 0 {
            return Err(Errno::IO);
        }
        bytes = &bytes[written..];
        at += written as u64;
    }
    Ok(())
}
