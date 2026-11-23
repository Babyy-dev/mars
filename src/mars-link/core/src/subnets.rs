use std::collections::BTreeMap;
use std::fmt;
use std::net::Ipv4Addr;
use std::str::FromStr;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use serde::Deserialize;
use serde::Serialize;

use crate::networks::LocalNetwork;

const WIDEST_PREFIX: u8 = 22;
const NARROWEST_PREFIX: u8 = 30;
const KEPT_UNTOLD: Duration = Duration::from_hours(24 * 60);
const RETOLD_AFTER: Duration = Duration::from_hours(24);
const MOST_PER_PLACE: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) struct Subnet {
    base: Ipv4Addr,
    prefix: u8,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct NotASubnet;

impl Subnet {
    pub(crate) fn new(address: Ipv4Addr, prefix: u8) -> Option<Self> {
        let mask = mask_of(prefix)?;
        Some(Self {
            base: Ipv4Addr::from_bits(address.to_bits() & mask),
            prefix,
        })
    }

    pub(crate) fn of(network: &LocalNetwork) -> Option<Self> {
        let prefix = u8::try_from(network.netmask.to_bits().leading_ones()).ok()?;
        Self::new(network.address, prefix)
    }

    pub(crate) fn worth_reaching(self) -> bool {
        self.base.is_private() && (WIDEST_PREFIX..=NARROWEST_PREFIX).contains(&self.prefix)
    }

    pub(crate) fn contains(self, address: Ipv4Addr) -> bool {
        mask_of(self.prefix).is_some_and(|mask| address.to_bits() & mask == self.base.to_bits())
    }

    pub(crate) fn hosts(self) -> impl Iterator<Item = Ipv4Addr> {
        let first = self.base.to_bits();
        let size = 1u32 << (32 - u32::from(self.prefix));
        (1..size.saturating_sub(1)).map(move |offset| Ipv4Addr::from_bits(first + offset))
    }
}

fn mask_of(prefix: u8) -> Option<u32> {
    match prefix {
        0 => Some(0),
        1..=32 => Some(u32::MAX << (32 - u32::from(prefix))),
        _ => None,
    }
}

impl fmt::Display for Subnet {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}/{}", self.base, self.prefix)
    }
}

impl FromStr for Subnet {
    type Err = NotASubnet;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (address, prefix) = text.split_once('/').ok_or(NotASubnet)?;
        let address: Ipv4Addr = address.parse().map_err(|_| NotASubnet)?;
        let prefix: u8 = prefix.parse().map_err(|_| NotASubnet)?;
        let subnet = Self::new(address, prefix).ok_or(NotASubnet)?;
        if subnet.base == address {
            Ok(subnet)
        } else {
            Err(NotASubnet)
        }
    }
}

impl Serialize for Subnet {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Subnet {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse()
            .map_err(|_| serde::de::Error::custom(format!("not a subnet: {text}")))
    }
}

#[derive(Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct KnownSubnets {
    places: BTreeMap<String, BTreeMap<Subnet, u64>>,
}

impl KnownSubnets {
    pub(crate) fn learn(
        &mut self,
        place: &str,
        told: &[Subnet],
        own: &[Subnet],
        now: SystemTime,
    ) -> bool {
        let now = seconds(now);
        let fresh = now.saturating_sub(RETOLD_AFTER.as_secs());
        let mut changed = false;
        let kept = self.places.entry(place.to_owned()).or_default();
        for &subnet in told {
            if !subnet.worth_reaching() || own.contains(&subnet) {
                continue;
            }
            let last = kept.entry(subnet).or_insert(0);
            if *last < fresh {
                *last = now;
                changed = true;
            }
        }
        while kept.len() > MOST_PER_PLACE {
            let oldest = kept
                .iter()
                .min_by_key(|&(_, &told_at)| told_at)
                .map(|(&subnet, _)| subnet);
            if let Some(oldest) = oldest {
                kept.remove(&oldest);
            }
        }
        if kept.is_empty() {
            self.places.remove(place);
        }
        changed
    }

    pub(crate) fn forget_untold(&mut self, now: SystemTime) -> bool {
        let oldest_kept = seconds(now).saturating_sub(KEPT_UNTOLD.as_secs());
        let before = self.count();
        for kept in self.places.values_mut() {
            kept.retain(|_, told_at| *told_at >= oldest_kept);
        }
        self.places.retain(|_, kept| !kept.is_empty());
        self.count() != before
    }

    pub(crate) fn to_reach(&self, place: &str, own: &[Subnet]) -> Vec<Subnet> {
        self.places
            .get(place)
            .into_iter()
            .flat_map(BTreeMap::keys)
            .copied()
            .filter(|subnet| {
                !own.iter()
                    .any(|mine| mine.contains(subnet.base) || subnet.contains(mine.base))
            })
            .collect()
    }

    fn count(&self) -> usize {
        self.places.values().map(BTreeMap::len).sum()
    }
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subnet(text: &str) -> Subnet {
        text.parse().unwrap()
    }

    fn days(count: u64) -> Duration {
        Duration::from_hours(24 * count)
    }

    #[test]
    fn only_private_ranges_of_a_few_hundred_hosts_are_worth_reaching() {
        assert!(subnet("192.168.2.0/24").worth_reaching());
        assert!(subnet("10.0.4.0/22").worth_reaching());
        assert!(subnet("172.16.0.0/30").worth_reaching());
        assert!(!subnet("10.0.0.0/21").worth_reaching());
        assert!(!subnet("10.0.0.0/8").worth_reaching());
        assert!(!subnet("100.64.0.0/24").worth_reaching());
        assert!(!subnet("8.8.8.0/24").worth_reaching());
        assert!(!subnet("127.0.0.0/24").worth_reaching());
        assert!(!subnet("192.168.1.4/31").worth_reaching());
    }

    #[test]
    fn text_round_trips_and_stray_host_bits_are_refused() {
        assert_eq!(subnet("192.168.2.0/24").to_string(), "192.168.2.0/24");
        assert_eq!("192.168.2.7/24".parse::<Subnet>(), Err(NotASubnet));
        assert_eq!("192.168.2.0".parse::<Subnet>(), Err(NotASubnet));
        assert_eq!("192.168.2.0/33".parse::<Subnet>(), Err(NotASubnet));
        let network = LocalNetwork {
            address: Ipv4Addr::new(192, 168, 20, 77),
            netmask: Ipv4Addr::new(255, 255, 255, 0),
            broadcast: Ipv4Addr::new(192, 168, 20, 255),
        };
        assert_eq!(Subnet::of(&network), Some(subnet("192.168.1.0/24")));
    }

    #[test]
    fn hosts_leave_out_the_network_and_broadcast_addresses() {
        let hosts: Vec<Ipv4Addr> = subnet("192.168.2.0/24").hosts().collect();
        assert_eq!(hosts.len(), 254);
        assert_eq!(hosts[0], Ipv4Addr::new(192, 168, 30, 1));
        assert_eq!(hosts[253], Ipv4Addr::new(192, 168, 30, 254));
        assert_eq!(subnet("10.0.4.0/22").hosts().count(), 1022);
    }

    #[test]
    fn learning_keeps_others_per_place_and_skips_its_own() {
        let mut known = KnownSubnets::default();
        let own = [subnet("192.168.1.0/24"), subnet("10.42.0.0/24")];
        let told = [
            subnet("192.168.2.0/24"),
            subnet("10.42.0.0/24"),
            subnet("10.0.0.0/8"),
        ];
        let now = SystemTime::now();
        assert!(known.learn("home", &told, &own, now));
        assert_eq!(known.to_reach("home", &own), [subnet("192.168.2.0/24")]);
        assert!(known.to_reach("cafe", &own).is_empty());
        assert!(
            known
                .to_reach("home", &[subnet("192.168.2.0/24")])
                .is_empty()
        );
    }

    #[test]
    fn a_repeat_within_a_day_changes_nothing_worth_saving() {
        let mut known = KnownSubnets::default();
        let told = [subnet("192.168.2.0/24")];
        let now = SystemTime::now();
        assert!(known.learn("home", &told, &[], now));
        assert!(!known.learn("home", &told, &[], now + Duration::from_hours(3)));
        assert!(known.learn("home", &told, &[], now + days(2)));
    }

    #[test]
    fn untold_for_sixty_days_is_forgotten() {
        let mut known = KnownSubnets::default();
        let start = SystemTime::now();
        known.learn("home", &[subnet("192.168.2.0/24")], &[], start);
        known.learn("home", &[subnet("192.168.3.0/24")], &[], start + days(30));
        assert!(!known.forget_untold(start + days(59)));
        assert!(known.forget_untold(start + days(61)));
        assert_eq!(known.to_reach("home", &[]), [subnet("192.168.3.0/24")]);
        assert!(known.forget_untold(start + days(91)));
        assert_eq!(known, KnownSubnets::default());
    }

    #[test]
    fn a_place_keeps_at_most_a_few_and_drops_the_oldest() {
        let mut known = KnownSubnets::default();
        let start = SystemTime::now();
        for third in 0..10u8 {
            let told = [Subnet::new(Ipv4Addr::new(192, 168, third, 0), 24).unwrap()];
            known.learn("home", &told, &[], start + days(u64::from(third) * 2));
        }
        let kept = known.to_reach("home", &[]);
        assert_eq!(kept.len(), MOST_PER_PLACE);
        assert!(!kept.contains(&subnet("192.168.0.0/24")));
        assert!(kept.contains(&subnet("192.168.9.0/24")));
    }

    #[test]
    fn the_json_is_places_of_subnets_with_when_last_told() {
        let mut known = KnownSubnets::default();
        let at = UNIX_EPOCH + Duration::from_hours(500_000);
        known.learn(
            "192.168.1.0/24 02:00:00:00:00:01",
            &[subnet("192.168.2.0/24")],
            &[],
            at,
        );
        let text = serde_json::to_string(&known).unwrap();
        assert_eq!(
            text,
            r#"{"192.168.1.0/24 02:00:00:00:00:01":{"192.168.2.0/24":1800000000}}"#
        );
        assert_eq!(serde_json::from_str::<KnownSubnets>(&text).unwrap(), known);
    }
}
