use std::io;
use std::os::fd::OwnedFd;
use std::time::Duration;

use rustix::io::Errno;
use rustix::net::{self, AddressFamily, RecvFlags, SocketType, netlink};
use tokio::io::unix::AsyncFd;
use tokio::time;

const KERNEL_BROADCAST_GROUP: u32 = 1;
const RECEIVE_BUFFER_BYTES: usize = 65536;
const FIELD_SEPARATOR: u8 = 0;

pub(crate) struct Uevents(AsyncFd<OwnedFd>);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Uevent {
    fields: Vec<(String, String)>,
}

impl Uevent {
    #[must_use]
    pub(crate) fn parse(message: &[u8]) -> Uevent {
        let fields = message
            .split(|byte| *byte == FIELD_SEPARATOR)
            .filter_map(|field| {
                let field = String::from_utf8_lossy(field);
                let (key, value) = field.split_once('=')?;
                Some((key.to_string(), value.to_string()))
            })
            .collect();
        Uevent { fields }
    }

    #[must_use]
    pub(crate) fn field(&self, key: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }
}

impl Uevents {
    pub(crate) fn open() -> io::Result<Uevents> {
        let fd = net::socket_with(
            AddressFamily::NETLINK,
            SocketType::DGRAM,
            net::SocketFlags::NONBLOCK | net::SocketFlags::CLOEXEC,
            Some(netlink::KOBJECT_UEVENT),
        )?;
        net::bind(
            &fd,
            &netlink::SocketAddrNetlink::new(0, KERNEL_BROADCAST_GROUP),
        )?;
        Ok(Uevents(super::readable_fd(fd)?))
    }

    pub(crate) async fn event(&self, needle: &[u8], settle: Duration) -> io::Result<()> {
        loop {
            let mut guard = self.0.readable().await?;
            let hit = drain_any_carrying(guard.get_inner(), needle);
            guard.clear_ready();
            if hit {
                time::sleep(settle).await;
                drain_any_carrying(self.0.get_ref(), needle);
                return Ok(());
            }
        }
    }

    pub(crate) async fn messages(&self) -> io::Result<Vec<Uevent>> {
        loop {
            let mut guard = self.0.readable().await?;
            let read = drained(guard.get_inner());
            guard.clear_ready();
            if !read.is_empty() {
                return Ok(read);
            }
        }
    }
}

fn drained(fd: &OwnedFd) -> Vec<Uevent> {
    let mut buf = vec![0u8; RECEIVE_BUFFER_BYTES];
    let mut read = Vec::new();
    loop {
        match net::recv(fd, &mut buf[..], RecvFlags::DONTWAIT) {
            Ok((length, _)) => read.push(Uevent::parse(&buf[..length.min(buf.len())])),
            Err(Errno::INTR) => {}
            Err(Errno::AGAIN) => return read,
            Err(error) => {
                log::debug!("uevents: {error}");
                return read;
            }
        }
    }
}

fn drain_any_carrying(fd: &OwnedFd, needle: &[u8]) -> bool {
    let mut buf = vec![0u8; RECEIVE_BUFFER_BYTES];
    let mut hit = false;
    loop {
        match net::recv(fd, &mut buf[..], RecvFlags::DONTWAIT) {
            Ok((n, _)) => hit |= contains(&buf[..n.min(buf.len())], needle),
            Err(Errno::AGAIN) => return hit,
            Err(Errno::INTR) => {}
            Err(_) => return true,
        }
    }
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kernel_message_reads_as_its_fields_after_the_header() {
        let message = b"add@/devices/pci0000:00/usb3/3-1\0ACTION=add\0DEVPATH=/devices/pci0000:00/usb3/3-1\0SUBSYSTEM=usb\0DEVTYPE=usb_device\0PRODUCT=46d/c52b/1211\0SEQNUM=5123\0";
        let uevent = Uevent::parse(message);
        assert_eq!(uevent.field("ACTION"), Some("add"));
        assert_eq!(uevent.field("SUBSYSTEM"), Some("usb"));
        assert_eq!(uevent.field("DEVTYPE"), Some("usb_device"));
        assert_eq!(uevent.field("PRODUCT"), Some("46d/c52b/1211"));
        assert_eq!(uevent.field("DRIVER"), None);
    }
}
