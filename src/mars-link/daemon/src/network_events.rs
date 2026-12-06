use std::io;
use std::os::fd::OwnedFd;

use rustix::io::Errno;
use rustix::net;
use rustix::net::AddressFamily;
use rustix::net::RecvFlags;
use rustix::net::SocketFlags;
use rustix::net::SocketType;
use rustix::net::netlink::SocketAddrNetlink;
use tokio::io::unix::AsyncFd;

use crate::readable_fd::readable_fd;

const RTNLGRP_LINK: u32 = 1;
const RTNLGRP_IPV4_IFADDR: u32 = 5;
const RECEIVE_BUFFER_LEN: usize = 65_536;

pub(crate) struct NetworkEvents {
    socket: AsyncFd<OwnedFd>,
}

impl NetworkEvents {
    pub(crate) fn open() -> io::Result<Self> {
        Self::of_groups(group_bit(RTNLGRP_LINK) | group_bit(RTNLGRP_IPV4_IFADDR))
    }

    pub(crate) fn of_links() -> io::Result<Self> {
        Self::of_groups(group_bit(RTNLGRP_LINK))
    }

    fn of_groups(groups: u32) -> io::Result<Self> {
        let socket = net::socket_with(
            AddressFamily::NETLINK,
            SocketType::RAW,
            SocketFlags::NONBLOCK | SocketFlags::CLOEXEC,
            None,
        )?;
        net::bind(&socket, &SocketAddrNetlink::new(0, groups))?;
        Ok(Self {
            socket: readable_fd(socket)?,
        })
    }

    pub(crate) async fn changed(&self) -> io::Result<()> {
        loop {
            let mut guard = self.socket.readable().await?;
            let drained_any = drain(guard.get_inner());
            guard.clear_ready();
            if drained_any {
                return Ok(());
            }
        }
    }
}

const fn group_bit(group: u32) -> u32 {
    1 << (group - 1)
}

fn drain(socket: &OwnedFd) -> bool {
    let mut buffer = vec![0; RECEIVE_BUFFER_LEN];
    let mut drained_any = false;
    loop {
        match net::recv(socket, &mut buffer[..], RecvFlags::DONTWAIT) {
            Ok(_) => drained_any = true,
            Err(Errno::AGAIN) => return drained_any,
            Err(Errno::INTR) => {}
            Err(_) => return true,
        }
    }
}
