use std::io;
use std::os::fd::OwnedFd;
use std::time::Duration;

use rustix::io::Errno;
use rustix::net::{self, AddressFamily, RecvFlags, SocketType, netlink};
use tokio::io::unix::AsyncFd;
use tokio::time;

const KERNEL_BROADCAST_GROUP: u32 = 1;
const POWER_BURST_SETTLE: Duration = Duration::from_millis(200);
const RECEIVE_BUFFER_BYTES: usize = 65536;

pub(crate) struct Uevents(AsyncFd<OwnedFd>);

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
        Ok(Uevents(crate::util::readable_fd(fd)?))
    }

    pub(super) async fn power_event(&self) -> io::Result<()> {
        self.event(b"SUBSYSTEM=power_supply", POWER_BURST_SETTLE)
            .await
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
