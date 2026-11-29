use std::ffi::c_void;
use std::fs::File;
use std::io;
use std::ops::Deref;
use std::ptr;
use std::slice;

use rustix::mm;
use rustix::mm::MapFlags;
use rustix::mm::ProtFlags;

pub(crate) struct Mapping {
    start: *mut c_void,
    len: usize,
}

impl Mapping {
    pub(crate) fn of_file(file: &File, len: usize) -> io::Result<Mapping> {
        // SAFETY: no address hint and no MAP_FIXED, so the new mapping overlaps no Rust memory.
        let start = unsafe {
            mm::mmap(
                ptr::null_mut(),
                len,
                ProtFlags::READ,
                MapFlags::PRIVATE,
                file,
                0,
            )
        }?;
        Ok(Mapping { start, len })
    }
}

impl Deref for Mapping {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        // SAFETY: `len` readable bytes until drop; the file is replaced only by rename (CONTEXT).
        unsafe { slice::from_raw_parts(self.start.cast::<u8>(), self.len) }
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: exactly the mapping made in `of_file`, unmapped once, no slice outlives self.
        let unmapped = unsafe { mm::munmap(self.start, self.len) };
        unmapped.expect("unmapping a whole mapping this value owns succeeds");
    }
}

// SAFETY: a read-only mapping owned by this value alone; a move carries only the address.
unsafe impl Send for Mapping {}

// SAFETY: every access is a shared read of memory nothing writes to.
unsafe impl Sync for Mapping {}
