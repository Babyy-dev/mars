use std::io;
use std::io::ErrorKind;
use std::path::PathBuf;

use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::net::UnixStream;

const NOTIFIER_INTERFACE: &str = "hyprland_lock_notifier_v1";
const NOTIFIER_VERSION: u32 = 1;
const HEADER_BYTES: usize = 8;
const READ_CHUNK_BYTES: usize = 4096;
const WORD_BYTES: usize = 4;

const DISPLAY: u32 = 1;
const REGISTRY: u32 = 2;
const SYNC_CALLBACK: u32 = 3;
const NOTIFIER: u32 = 4;
const NOTIFICATION: u32 = 5;

const DISPLAY_SYNC: u16 = 0;
const DISPLAY_GET_REGISTRY: u16 = 1;
const REGISTRY_BIND: u16 = 0;
const NOTIFIER_GET_LOCK_NOTIFICATION: u16 = 1;

const DISPLAY_ERROR: u32 = 0;
const REGISTRY_GLOBAL: u32 = 0;
const CALLBACK_DONE: u32 = 0;
const NOTIFICATION_LOCKED: u32 = 0;
const NOTIFICATION_UNLOCKED: u32 = 1;

#[must_use]
pub(super) fn socket() -> Option<PathBuf> {
    let name = std::env::var("WAYLAND_DISPLAY")
        .ok()
        .filter(|s| !s.is_empty())?;
    Some(if name.starts_with('/') {
        PathBuf::from(name)
    } else {
        mars_core_proto::paths::runtime_dir().join(name)
    })
}

pub(super) async fn follow(mut report_locked: impl FnMut(bool)) -> io::Result<()> {
    let path = socket().ok_or_else(|| io::Error::new(ErrorKind::NotFound, "no WAYLAND_DISPLAY"))?;
    let mut stream = UnixStream::connect(&path).await?;
    let mut hello = request(DISPLAY, DISPLAY_GET_REGISTRY, &REGISTRY.to_ne_bytes());
    hello.extend(request(DISPLAY, DISPLAY_SYNC, &SYNC_CALLBACK.to_ne_bytes()));
    stream.write_all(&hello).await?;
    let mut notifier_global = None;
    let mut received = Vec::new();
    loop {
        while let Some(event) = take_event(&mut received)? {
            match event.kind() {
                (DISPLAY, DISPLAY_ERROR) => return Err(display_error(&event)),
                (REGISTRY, REGISTRY_GLOBAL) => {
                    notifier_global = event.notifier_global().or(notifier_global);
                }
                (SYNC_CALLBACK, CALLBACK_DONE) => {
                    let global = notifier_global.ok_or_else(|| {
                        io::Error::new(
                            ErrorKind::Unsupported,
                            format!("the compositor has no {NOTIFIER_INTERFACE}"),
                        )
                    })?;
                    stream.write_all(&ask_for_notifications(global)).await?;
                }
                (NOTIFICATION, NOTIFICATION_LOCKED) => report_locked(true),
                (NOTIFICATION, NOTIFICATION_UNLOCKED) => report_locked(false),
                _ => {}
            }
        }
        read_more(&mut stream, &mut received).await?;
    }
}

#[derive(Debug, Clone, Copy)]
struct Global {
    name: u32,
    version: u32,
}

struct Event {
    bytes: Vec<u8>,
}

impl Event {
    fn kind(&self) -> (u32, u32) {
        let object = word(&self.bytes, 0).expect("an event holds its header");
        let header = word(&self.bytes, WORD_BYTES).expect("an event holds its header");
        (object, header & 0xffff)
    }

    fn notifier_global(&self) -> Option<Global> {
        let name = word(&self.bytes, 8)?;
        let (interface, next) = read_string(&self.bytes, 12)?;
        (interface == NOTIFIER_INTERFACE).then(|| Global {
            name,
            version: word(&self.bytes, next).unwrap_or(NOTIFIER_VERSION),
        })
    }
}

fn take_event(received: &mut Vec<u8>) -> io::Result<Option<Event>> {
    let Some(header) = word(received, WORD_BYTES) else {
        return Ok(None);
    };
    let size = (header >> 16) as usize;
    if size < HEADER_BYTES {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "a message shorter than its header",
        ));
    }
    if received.len() < size {
        return Ok(None);
    }
    Ok(Some(Event {
        bytes: received.drain(..size).collect(),
    }))
}

async fn read_more(stream: &mut UnixStream, received: &mut Vec<u8>) -> io::Result<()> {
    let mut chunk = [0u8; READ_CHUNK_BYTES];
    let count = stream.read(&mut chunk).await?;
    if count == 0 {
        return Err(io::Error::new(
            ErrorKind::UnexpectedEof,
            "the compositor hung up",
        ));
    }
    received.extend_from_slice(&chunk[..count]);
    Ok(())
}

fn display_error(event: &Event) -> io::Error {
    let text = read_string(&event.bytes, 16)
        .map(|(text, _)| text)
        .unwrap_or_default();
    let code = word(&event.bytes, 12).unwrap_or(0);
    io::Error::other(format!("Wayland error {code}: {text}"))
}

fn ask_for_notifications(notifier: Global) -> Vec<u8> {
    let mut bind = notifier.name.to_ne_bytes().to_vec();
    bind.extend(string(NOTIFIER_INTERFACE));
    bind.extend_from_slice(&notifier.version.min(NOTIFIER_VERSION).to_ne_bytes());
    bind.extend_from_slice(&NOTIFIER.to_ne_bytes());
    let mut requests = request(REGISTRY, REGISTRY_BIND, &bind);
    requests.extend(request(
        NOTIFIER,
        NOTIFIER_GET_LOCK_NOTIFICATION,
        &NOTIFICATION.to_ne_bytes(),
    ));
    requests
}

fn request(object: u32, opcode: u16, args: &[u8]) -> Vec<u8> {
    let size = u32::try_from(HEADER_BYTES + args.len()).expect("a request is a few words long");
    let mut bytes = Vec::with_capacity(size as usize);
    bytes.extend_from_slice(&object.to_ne_bytes());
    bytes.extend_from_slice(&((size << 16) | u32::from(opcode)).to_ne_bytes());
    bytes.extend_from_slice(args);
    bytes
}

fn string(text: &str) -> Vec<u8> {
    let length_with_nul = u32::try_from(text.len() + 1).expect("an interface name is short");
    let mut bytes = length_with_nul.to_ne_bytes().to_vec();
    bytes.extend_from_slice(text.as_bytes());
    bytes.push(0);
    bytes.resize(bytes.len().next_multiple_of(WORD_BYTES), 0);
    bytes
}

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_ne_bytes(
        bytes.get(at..at + WORD_BYTES)?.try_into().ok()?,
    ))
}

fn read_string(bytes: &[u8], at: usize) -> Option<(String, usize)> {
    let length_with_nul = word(bytes, at)? as usize;
    let start = at + WORD_BYTES;
    let text = bytes.get(start..start + length_with_nul.saturating_sub(1))?;
    let next = start + length_with_nul.next_multiple_of(WORD_BYTES);
    Some((String::from_utf8_lossy(text).into_owned(), next))
}
