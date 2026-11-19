use std::io;
use std::net::Ipv4Addr;
use std::os::fd::OwnedFd;

use nix::ifaddrs;
use nix::net::if_::InterfaceFlags;
use rustix::io::Errno;
use rustix::net;
use rustix::net::AddressFamily;
use rustix::net::RecvFlags;
use rustix::net::SocketFlags;
use rustix::net::SocketType;
use rustix::net::netlink::SocketAddrNetlink;
use tokio::io::unix::AsyncFd;

use crate::readable_fd::readable_fd;

const RTNLGRP_IPV4_IFADDR: u32 = 5;
const RECEIVE_BUFFER_LEN: usize = 65_536;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct LocalNetwork {
    pub(crate) address: Ipv4Addr,
    pub(crate) broadcast: Ipv4Addr,
}

#[must_use]
pub(crate) fn local_networks() -> Vec<LocalNetwork> {
    let Ok(interfaces) = ifaddrs::getifaddrs() else {
        return Vec::new();
    };
    let mut networks: Vec<LocalNetwork> = interfaces
        .filter(|interface| {
            interface.flags.contains(InterfaceFlags::IFF_UP)
                && !interface.flags.contains(InterfaceFlags::IFF_LOOPBACK)
        })
        .filter_map(|interface| {
            let address = interface.address?.as_sockaddr_in()?.ip();
            let netmask = interface.netmask?.as_sockaddr_in()?.ip();
            let broadcast = Ipv4Addr::from_bits(address.to_bits() | !netmask.to_bits());
            address
                .is_private()
                .then_some(LocalNetwork { address, broadcast })
        })
        .collect();
    networks.sort_by_key(|network| network.address);
    networks.dedup();
    networks
}

pub(crate) struct AddressEvents {
    socket: AsyncFd<OwnedFd>,
}

impl AddressEvents {
    pub(crate) fn open() -> io::Result<Self> {
        let socket = net::socket_with(
            AddressFamily::NETLINK,
            SocketType::RAW,
            SocketFlags::NONBLOCK | SocketFlags::CLOEXEC,
            None,
        )?;
        net::bind(
            &socket,
            &SocketAddrNetlink::new(0, 1 << (RTNLGRP_IPV4_IFADDR - 1)),
        )?;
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
