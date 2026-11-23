use std::io::ErrorKind;
use std::io::Read;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::path::PathBuf;

use rustix::net;
use rustix::net::AddressFamily;
use rustix::net::SocketAddrUnix;
use rustix::net::SocketFlags;
use rustix::net::SocketType;

use super::package_counters::PackageCounters;

const PUBLISHED_SOCKET: &str = "run/mars/energy.sock";
const POWERCAP: &str = "sys/class/powercap";
const RECEIVE_CHUNK_BYTES: usize = 512;

pub(super) struct Reading {
    pub(super) tick: u64,
    pub(super) counters: PackageCounters,
}

pub(super) enum PackageMeter {
    Published(PublishedMeter),
    Sysfs(PathBuf),
}

impl PackageMeter {
    pub(super) fn find(root: &Path) -> Option<PackageMeter> {
        let socket = root.join(PUBLISHED_SOCKET);
        if socket.exists() {
            return Some(PackageMeter::Published(PublishedMeter {
                socket,
                pending: None,
            }));
        }
        let powercap = root.join(POWERCAP);
        let readable = !PackageCounters::from_powercap(&powercap).is_empty();
        readable.then_some(PackageMeter::Sysfs(powercap))
    }

    pub(super) fn poll(&mut self, tick: u64) -> Option<Reading> {
        let reading = match self {
            PackageMeter::Published(meter) => meter.poll(tick)?,
            PackageMeter::Sysfs(powercap) => Reading {
                tick,
                counters: PackageCounters::from_powercap(powercap),
            },
        };
        (!reading.counters.is_empty()).then_some(reading)
    }
}

pub(super) struct PublishedMeter {
    socket: PathBuf,
    pending: Option<PendingReading>,
}

impl PublishedMeter {
    fn poll(&mut self, tick: u64) -> Option<Reading> {
        let finished = match self.pending.take() {
            None => None,
            Some(mut pending) => match pending.receive() {
                Received::Partly => {
                    self.pending = Some(pending);
                    return None;
                }
                Received::All => Some(pending.into_reading()),
            },
        };
        self.pending = connect_without_waiting(&self.socket)
            .ok()
            .map(|stream| PendingReading {
                stream,
                tick,
                received: Vec::new(),
            });
        finished
    }
}

enum Received {
    Partly,
    All,
}

struct PendingReading {
    stream: UnixStream,
    tick: u64,
    received: Vec<u8>,
}

impl PendingReading {
    fn receive(&mut self) -> Received {
        let mut chunk = [0; RECEIVE_CHUNK_BYTES];
        loop {
            match self.stream.read(&mut chunk) {
                Ok(0) => return Received::All,
                Ok(count) => self.received.extend_from_slice(&chunk[..count]),
                Err(error) if error.kind() == ErrorKind::WouldBlock => return Received::Partly,
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => return Received::All,
            }
        }
    }

    fn into_reading(self) -> Reading {
        let text = String::from_utf8_lossy(&self.received);
        Reading {
            tick: self.tick,
            counters: PackageCounters::from_published(&text),
        }
    }
}

fn connect_without_waiting(socket: &Path) -> rustix::io::Result<UnixStream> {
    let flags = SocketFlags::NONBLOCK | SocketFlags::CLOEXEC;
    let fd = net::socket_with(AddressFamily::UNIX, SocketType::STREAM, flags, None)?;
    net::connect(&fd, &SocketAddrUnix::new(socket)?)?;
    Ok(UnixStream::from(fd))
}
