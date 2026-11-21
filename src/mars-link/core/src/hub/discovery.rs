use std::collections::HashSet;
use std::net::IpAddr;
use std::net::SocketAddr;
use std::time::Duration;
use std::time::Instant;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use mars_link_proto::Beacon;
use mars_link_proto::BeaconKey;
use mars_link_proto::BeaconKind;
use mars_link_proto::PeerBeaconKey;
use mars_link_proto::PublicKey;
use mars_link_proto::beacon_port;

use super::Hub;
use crate::networks::LocalNetwork;
use crate::networks::local_networks;
use crate::store::Pair;

const FIRST_INTERVAL: Duration = Duration::from_secs(2);
const LONGEST_INTERVAL: Duration = Duration::from_mins(5);
const DAY: Duration = Duration::from_hours(24);
const AFTER_MIDNIGHT: Duration = Duration::from_secs(1);

pub(super) struct Announcing {
    next: Option<Instant>,
    interval: Duration,
}

impl Default for Announcing {
    fn default() -> Self {
        Self {
            next: None,
            interval: FIRST_INTERVAL,
        }
    }
}

impl Announcing {
    pub(super) fn next_at(&self) -> Option<Instant> {
        self.next
    }

    pub(super) fn restart(&mut self) {
        self.interval = FIRST_INTERVAL;
        self.next = Some(Instant::now());
    }

    fn after_round(&mut self, anyone_missing: bool) {
        if !anyone_missing {
            self.next = None;
            return;
        }
        self.next = Some(Instant::now() + self.interval);
        self.interval = (self.interval * 2).min(LONGEST_INTERVAL);
    }
}

impl Hub {
    pub(super) fn refresh_networks(&mut self) {
        let networks = local_networks();
        if networks == self.networks {
            return;
        }
        let joined_one = networks
            .iter()
            .any(|network| !self.networks.contains(network));
        let gone: Vec<LocalNetwork> = self
            .networks
            .iter()
            .filter(|network| !networks.contains(network))
            .copied()
            .collect();
        log::info!("local networks now {networks:?}");
        self.networks = networks;
        self.end_links_through(&gone);
        if joined_one {
            self.announcing.restart();
        }
    }

    pub(super) fn refresh_beacon_ports(&mut self) {
        let now = SystemTime::now();
        let days = [now - DAY, now, now + DAY];
        let ports: HashSet<u16> = self
            .pairs
            .iter()
            .flat_map(|pair| days.map(|day| beacon_port(&pair.secret, day)))
            .collect();
        self.beacon_sockets.listen_on(&ports);
    }

    pub(super) fn announce(&mut self) {
        let now = SystemTime::now();
        let me = self.identity.public();
        let broadcasts: Vec<IpAddr> = self
            .networks
            .iter()
            .map(|network| IpAddr::V4(network.broadcast))
            .collect();
        for pair in self
            .pairs
            .iter()
            .filter(|pair| !self.has_network_link(pair.key))
        {
            let key = BeaconKey::for_sender(&pair.secret, &me);
            let port = beacon_port(&pair.secret, now);
            let beacon = self.beacon(now, BeaconKind::Announce);
            for target in broadcasts.iter().copied().chain(pair.last_address) {
                self.beacon_sockets
                    .send_if_possible(&key.seal(beacon), SocketAddr::new(target, port));
            }
        }
        let anyone_missing = self
            .pairs
            .iter()
            .any(|pair| !self.has_network_link(pair.key));
        self.announcing.after_round(anyone_missing);
    }

    pub(super) fn on_datagram(&mut self, bytes: &[u8], from: SocketAddr) {
        let now = SystemTime::now();
        let keys: Vec<PeerBeaconKey> = self.pairs.iter().map(receiving_key).collect();
        let Some(received) = self.inbox.accept(bytes, &keys, now) else {
            return;
        };
        let peer = received.from;
        if self.identity.public() < peer {
            self.dial(peer, SocketAddr::new(from.ip(), received.beacon.link_port));
        } else if received.beacon.kind == BeaconKind::Announce {
            self.answer_beacon(peer, from.ip(), now);
        }
    }

    fn answer_beacon(&self, peer: PublicKey, to: IpAddr, now: SystemTime) {
        let Some(pair) = self.pair(peer) else {
            return;
        };
        let key = BeaconKey::for_sender(&pair.secret, &self.identity.public());
        let datagram = key.seal(self.beacon(now, BeaconKind::Answer));
        let port = beacon_port(&pair.secret, now);
        self.beacon_sockets
            .send_if_possible(&datagram, SocketAddr::new(to, port));
    }

    fn beacon(&self, now: SystemTime, kind: BeaconKind) -> Beacon {
        Beacon {
            sent_at: now,
            link_port: self.link_port,
            kind,
        }
    }
}

fn receiving_key(pair: &Pair) -> PeerBeaconKey {
    PeerBeaconKey {
        peer: pair.key,
        key: BeaconKey::for_sender(&pair.secret, &pair.key),
    }
}

pub(super) fn next_utc_midnight(now: Instant) -> Instant {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let into_day = Duration::from_secs(since_epoch.as_secs() % DAY.as_secs());
    now + DAY.saturating_sub(into_day) + AFTER_MIDNIGHT
}
