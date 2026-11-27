use std::collections::HashMap;
use std::os::fd::OwnedFd;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use rustix::event::{EventfdFlags, PollFd, PollFlags};
use rustix::io::Errno;

const INIT: u32 = 26;
const FORGET: u32 = 2;
const INTERRUPT: u32 = 36;
const BATCH_FORGET: u32 = 42;
const IN_HEADER: usize = 40;
const OUT_HEADER: usize = 16;
const INIT_OUT: usize = 64;
const MAX_WRITE: u32 = 4096;
const READ_BUFFER: usize = 1 << 18;
const PARENT_HOPS: usize = 64;

type Held = Arc<Mutex<HashMap<u64, u32>>>;

pub(super) struct FuseHolder {
    held: Held,
    stop: OwnedFd,
    serving: JoinHandle<()>,
}

impl FuseHolder {
    pub(super) fn start(fuse: OwnedFd) -> std::io::Result<FuseHolder> {
        let held = Held::default();
        let stop = rustix::event::eventfd(0, EventfdFlags::CLOEXEC)?;
        let serving = {
            let held = Arc::clone(&held);
            let stop = stop.try_clone()?;
            std::thread::Builder::new()
                .name("dead-mount".into())
                .spawn(move || serve(&fuse, &stop, &held))?
        };
        Ok(FuseHolder {
            held,
            stop,
            serving,
        })
    }

    #[must_use]
    pub(super) fn held_threads_of_this_process(&self) -> usize {
        self.held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .filter(|thread| std::path::Path::new(&format!("/proc/self/task/{thread}")).exists())
            .count()
    }

    pub(super) fn stop(self) {
        let _woken = rustix::io::write(&self.stop, &1_u64.to_ne_bytes());
        let _ended = self.serving.join();
    }
}

struct Request<'a> {
    opcode: u32,
    unique: u64,
    pid: u32,
    body: &'a [u8],
}

impl Request<'_> {
    fn parse(bytes: &[u8]) -> Option<Request<'_>> {
        Some(Request {
            opcode: u32_at(bytes, 4)?,
            unique: u64_at(bytes, 8)?,
            pid: u32_at(bytes, 32)?,
            body: bytes.get(IN_HEADER..)?,
        })
    }
}

fn serve(fuse: &OwnedFd, stop: &OwnedFd, held: &Mutex<HashMap<u64, u32>>) {
    let mut buffer = vec![0_u8; READ_BUFFER];
    while let Some(length) = next_request(fuse, stop, &mut buffer) {
        if let Some(request) = buffer.get(..length).and_then(Request::parse) {
            answer(fuse, &request, held);
        }
    }
}

fn next_request(fuse: &OwnedFd, stop: &OwnedFd, buffer: &mut [u8]) -> Option<usize> {
    loop {
        let mut ready = [
            PollFd::new(fuse, PollFlags::IN),
            PollFd::new(stop, PollFlags::IN),
        ];
        match rustix::event::poll(&mut ready, None) {
            Ok(_) | Err(Errno::INTR) => {}
            Err(_) => return None,
        }
        if !ready[1].revents().is_empty() {
            return None;
        }
        match rustix::io::read(fuse, &mut *buffer) {
            Ok(length) => return Some(length),
            Err(Errno::INTR | Errno::NOENT | Errno::AGAIN) => {}
            Err(_) => return None,
        }
    }
}

fn answer(fuse: &OwnedFd, request: &Request<'_>, held: &Mutex<HashMap<u64, u32>>) {
    let mut held = held.lock().unwrap_or_else(PoisonError::into_inner);
    match request.opcode {
        INIT => reply(fuse, request.unique, 0, &init_reply(request.body)),
        INTERRUPT => {
            if let Some(interrupted) = u64_at(request.body, 0)
                && held.remove(&interrupted).is_some()
            {
                reply(fuse, interrupted, -Errno::INTR.raw_os_error(), &[]);
            }
        }
        FORGET | BATCH_FORGET => {}
        _ if from_this_process_or_its_children(request.pid) => {
            held.insert(request.unique, request.pid);
        }
        _ => reply(fuse, request.unique, -Errno::IO.raw_os_error(), &[]),
    }
}

fn init_reply(init: &[u8]) -> [u8; INIT_OUT] {
    let mut out = [0_u8; INIT_OUT];
    out[0..4].copy_from_slice(&7_u32.to_ne_bytes());
    out[4..8].copy_from_slice(&u32_at(init, 4).unwrap_or(0).to_ne_bytes());
    out[8..12].copy_from_slice(&u32_at(init, 8).unwrap_or(0).to_ne_bytes());
    out[20..24].copy_from_slice(&MAX_WRITE.to_ne_bytes());
    out[24..28].copy_from_slice(&1_u32.to_ne_bytes());
    out
}

fn reply(fuse: &OwnedFd, unique: u64, error: i32, payload: &[u8]) {
    let length = u32::try_from(OUT_HEADER + payload.len()).unwrap_or(u32::MAX);
    let mut message = Vec::with_capacity(OUT_HEADER + payload.len());
    message.extend_from_slice(&length.to_ne_bytes());
    message.extend_from_slice(&error.to_ne_bytes());
    message.extend_from_slice(&unique.to_ne_bytes());
    message.extend_from_slice(payload);
    let _sent_or_gone = rustix::io::write(fuse, &message);
}

fn from_this_process_or_its_children(thread: u32) -> bool {
    let us = std::process::id();
    let mut process = status_field(thread, "Tgid:");
    for _ in 0..PARENT_HOPS {
        match process {
            Some(found) if found == us => return true,
            Some(found) if found > 1 => process = status_field(found, "PPid:"),
            _ => return false,
        }
    }
    false
}

fn status_field(pid: u32, field: &str) -> Option<u32> {
    std::fs::read_to_string(format!("/proc/{pid}/status"))
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix(field))?
        .trim()
        .parse()
        .ok()
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_ne_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_ne_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
}
