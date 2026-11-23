use std::fs;
use std::net::Ipv4Addr;

use crate::networks::LocalNetwork;
use crate::subnets::Subnet;

const ROUTES: &str = "/proc/net/route";
const NEIGHBOURS: &str = "/proc/net/arp";
const ROUTE_UP: u32 = 0x1;
const ROUTE_THROUGH_GATEWAY: u32 = 0x2;
const NEIGHBOUR_COMPLETE: u32 = 0x2;

pub(crate) fn current_place(given: Option<&str>, networks: &[LocalNetwork]) -> Option<String> {
    if let Some(given) = given {
        return Some(given.to_owned());
    }
    let routes = fs::read_to_string(ROUTES).ok()?;
    let (interface, gateway) = default_gateway(&routes)?;
    let subnet = networks
        .iter()
        .filter(|network| network.contains(gateway))
        .find_map(Subnet::of)?;
    let neighbours = fs::read_to_string(NEIGHBOURS).unwrap_or_default();
    Some(match hardware_address(&neighbours, gateway, &interface) {
        Some(hardware) => format!("{subnet} {hardware}"),
        None => format!("{subnet} via {gateway}"),
    })
}

fn default_gateway(routes: &str) -> Option<(String, Ipv4Addr)> {
    routes
        .lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let [
                interface,
                destination,
                gateway,
                flags,
                _,
                _,
                metric,
                mask,
                ..,
            ] = fields[..]
            else {
                return None;
            };
            let flags = u32::from_str_radix(flags, 16).ok()?;
            let usable = destination == "00000000"
                && mask == "00000000"
                && flags & ROUTE_UP != 0
                && flags & ROUTE_THROUGH_GATEWAY != 0;
            let gateway = u32::from_str_radix(gateway, 16).ok()?;
            let metric: u32 = metric.parse().ok()?;
            usable.then(|| {
                (
                    metric,
                    interface.to_owned(),
                    Ipv4Addr::from(gateway.to_ne_bytes()),
                )
            })
        })
        .min_by_key(|(metric, _, _)| *metric)
        .map(|(_, interface, gateway)| (interface, gateway))
}

fn hardware_address(neighbours: &str, gateway: Ipv4Addr, interface: &str) -> Option<String> {
    neighbours.lines().skip(1).find_map(|line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [address, _, flags, hardware, _, device, ..] = fields[..] else {
            return None;
        };
        let flags = u32::from_str_radix(flags.trim_start_matches("0x"), 16).ok()?;
        let matches = address.parse() == Ok(gateway)
            && device == interface
            && flags & NEIGHBOUR_COMPLETE != 0
            && hardware != "00:00:00:00:00:00";
        matches.then(|| hardware.to_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROUTES_TEXT: &str = "\
Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT
enp0s1\t00000000\t0101A8C0\t0003\t0\t0\t700\t00000000\t0\t0\t0
wlan0\t00000000\t0114A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0
wlan0\t0014A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0
";

    const NEIGHBOURS_TEXT: &str = "\
IP address       HW type     Flags       HW address            Mask     Device
192.168.1.9     0x1         0x2         aa:bb:cc:dd:ee:ff     *        wlan0
192.168.1.1     0x1         0x2         02:00:00:00:00:01     *        wlan0
";

    #[test]
    fn the_default_route_with_the_lowest_metric_wins() {
        let (interface, gateway) = default_gateway(ROUTES_TEXT).unwrap();
        assert_eq!(interface, "wlan0");
        if cfg!(target_endian = "little") {
            assert_eq!(gateway, Ipv4Addr::new(192, 168, 20, 1));
        }
    }

    #[test]
    fn no_default_route_means_no_gateway() {
        let only_local = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask
wlan0\t0014A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0
";
        assert_eq!(default_gateway(only_local), None);
    }

    #[test]
    fn the_gateways_hardware_address_comes_from_a_complete_entry_on_its_interface() {
        let gateway = Ipv4Addr::new(192, 168, 20, 1);
        assert_eq!(
            hardware_address(NEIGHBOURS_TEXT, gateway, "wlan0").as_deref(),
            Some("02:00:00:00:00:01")
        );
        assert_eq!(hardware_address(NEIGHBOURS_TEXT, gateway, "ap0"), None);
        let incomplete = NEIGHBOURS_TEXT.replace("0x2         10:02", "0x0         10:02");
        assert_eq!(hardware_address(&incomplete, gateway, "wlan0"), None);
    }

    #[test]
    fn a_place_the_caller_names_is_used_as_given() {
        assert_eq!(
            current_place(Some("192.168.2.0/24 via 192.168.2.1"), &[]).as_deref(),
            Some("192.168.2.0/24 via 192.168.2.1")
        );
    }
}
