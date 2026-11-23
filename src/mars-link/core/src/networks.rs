use std::net::IpAddr;
use std::net::Ipv4Addr;

use nix::ifaddrs;
use nix::net::if_::InterfaceFlags;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct LocalNetwork {
    pub(crate) address: Ipv4Addr,
    pub(crate) netmask: Ipv4Addr,
    pub(crate) broadcast: Ipv4Addr,
}

impl LocalNetwork {
    pub(crate) fn contains(&self, address: Ipv4Addr) -> bool {
        let mask = self.netmask.to_bits();
        address.to_bits() & mask == self.address.to_bits() & mask
    }
}

#[must_use]
pub(crate) fn interface_of(address: IpAddr) -> Option<String> {
    let interfaces = ifaddrs::getifaddrs().ok()?;
    interfaces
        .filter(|interface| {
            let held = interface.address.as_ref();
            held.and_then(|held| held.as_sockaddr_in())
                .map(|held| IpAddr::V4(held.ip()))
                .or_else(|| {
                    held.and_then(|held| held.as_sockaddr_in6())
                        .map(|held| IpAddr::V6(held.ip()))
                })
                == Some(address)
        })
        .map(|interface| interface.interface_name)
        .next()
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
            address.is_private().then_some(LocalNetwork {
                address,
                netmask,
                broadcast,
            })
        })
        .collect();
    networks.sort_by_key(|network| network.address);
    networks.dedup();
    networks
}
