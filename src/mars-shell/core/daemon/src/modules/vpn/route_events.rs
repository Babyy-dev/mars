use std::io;
use std::os::fd::OwnedFd;

use rustix::io::Errno;
use rustix::net::{self, AddressFamily, RecvFlags, SocketType, netlink};
use tokio::io::unix::AsyncFd;

const RTNLGRP_LINK: u32 = 1;
const RTNLGRP_IPV4_RULE: u32 = 8;
const RTNLGRP_IPV6_RULE: u32 = 19;
const LINKS: u32 = group_bit(RTNLGRP_LINK);
const IPV4_RULES: u32 = group_bit(RTNLGRP_IPV4_RULE);
const IPV6_RULES: u32 = group_bit(RTNLGRP_IPV6_RULE);
const RECEIVE_BUFFER_BYTES: usize = 65536;

const fn group_bit(group: u32) -> u32 {
    1 << (group - 1)
}

pub(super) struct RouteEvents(AsyncFd<OwnedFd>);

impl RouteEvents {
    pub(super) fn open() -> io::Result<RouteEvents> {
        let fd = net::socket_with(
            AddressFamily::NETLINK,
            SocketType::RAW,
            net::SocketFlags::NONBLOCK | net::SocketFlags::CLOEXEC,
            None,
        )?;
        net::bind(
            &fd,
            &netlink::SocketAddrNetlink::new(0, LINKS | IPV4_RULES | IPV6_RULES),
        )?;
        Ok(RouteEvents(crate::util::readable_fd(fd)?))
    }

    pub(super) async fn changed(&self) -> io::Result<()> {
        loop {
            let mut guard = self.0.readable().await?;
            let any = read_off(guard.get_inner());
            guard.clear_ready();
            if any {
                return Ok(());
            }
        }
    }
}

fn read_off(fd: &OwnedFd) -> bool {
    let mut buf = vec![0u8; RECEIVE_BUFFER_BYTES];
    let mut any = false;
    loop {
        match net::recv(fd, &mut buf[..], RecvFlags::DONTWAIT) {
            Ok(_) => any = true,
            Err(Errno::AGAIN) => return any,
            Err(Errno::INTR) => {}
            Err(_) => return true,
        }
    }
}
