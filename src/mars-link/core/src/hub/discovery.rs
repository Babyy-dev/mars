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
use crate::beacon_sockets::BeaconSockets;
use crate::beacon_sockets::Heard;
use crate::beacon_sockets::Sweeping;
use crate::networks::LocalNetwork;
use crate::networks::local_networks;
use crate::store::Pair;

const FIRST_INTERVAL: Duration = Duration::from_secs(2);
const LONGEST_INTERVAL: Duration = Duration::from_mins(5);
const LONGEST_WHILE_PAIRING: Duration = Duration::from_secs(8);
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

    fn after_round(&mut self, anyone_missing: bool, pairing: bool) {
        if !anyone_missing {
            self.next = None;
            return;
        }
        let longest = if pairing {
            LONGEST_WHILE_PAIRING
        } else {
            LONGEST_INTERVAL
        };
        self.next = Some(Instant::now() + self.interval);
        self.interval = (self.interval * 2).min(longest);
    }
}

impl Hub {
    pub(super) fn refresh_networks(&mut self) {
        #[cfg(not(test))]
        let networks = local_networks();
        #[cfg(test)]
        let networks = self.rig.networks.clone().unwrap_or_else(local_networks);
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
        self.tell_networks_to_everyone();
        if joined_one {
            self.announcing.restart();
        }
    }

    pub(super) fn refresh_beacon_ports(&mut self) {
        #[cfg(test)]
        if self.rig.deaf {
            return;
        }
        let now = SystemTime::now();
        let days = [now - DAY, now, now + DAY];
        let ports: HashSet<u16> = self
            .pairs
            .iter()
            .flat_map(|pair| days.map(|day| beacon_port(&pair.secret, day)))
            .chain(self.joining_beacon_port())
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
        let mut sweeping = Vec::new();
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
            sweeping.push((Sweeping::Sealed(key.seal(beacon)), port));
        }
        let pairing_beacon = self.pairing_beacon(now);
        let pairing = pairing_beacon.is_some();
        sweeping.extend(pairing_beacon);
        let anyone_missing = !sweeping.is_empty();
        if anyone_missing {
            self.sweep(sweeping);
        }
        self.announcing.after_round(anyone_missing, pairing);
    }

    fn sweep(&mut self, datagrams: Vec<(Sweeping, u16)>) {
        let subnets = self.subnets_to_reach();
        if subnets.is_empty() {
            if self.pairing.is_some() {
                log::debug!("pairing: no other network remembered here to reach a device on");
            }
            return;
        }
        log::info!(
            "reaching for {} device(s) across {subnets:?}",
            datagrams.len()
        );
        let hosts = subnets.iter().flat_map(|subnet| subnet.hosts()).collect();
        self.beacon_sockets.sweep(datagrams, hosts);
    }

    pub(super) fn on_datagram(&mut self, bytes: &[u8], from: SocketAddr, heard: Heard) {
        if heard == Heard::OnSender && self.heard_pairing_answer(bytes, from) {
            return;
        }
        if self.heard_pairing_beacon(bytes, from, heard) {
            return;
        }
        let now = SystemTime::now();
        let keys: Vec<PeerBeaconKey> = self.pairs.iter().map(receiving_key).collect();
        let Some(received) = self.inbox.accept(bytes, &keys, now) else {
            return;
        };
        let peer = received.from;
        let sight = Sight {
            heard,
            kind: received.beacon.kind,
            elsewhere: self.is_elsewhere(from.ip()),
            smaller_key: self.identity.public() < peer,
        };
        match sight.reaction() {
            Reaction::Dial => {
                if heard == Heard::OnSender {
                    log::info!("{peer} answered from {from}: dialing it");
                }
                self.dial(peer, SocketAddr::new(from.ip(), received.beacon.link_port));
            }
            Reaction::AnswerBack => {
                log::info!("{peer} reached in from {from}: answering back");
                self.answer_beacon(peer, now, |sockets, datagram, _| {
                    sockets.reply(heard, datagram, from);
                });
            }
            Reaction::AnswerAtBeaconPort => {
                self.answer_beacon(peer, now, |sockets, datagram, port| {
                    sockets.send_if_possible(datagram, SocketAddr::new(from.ip(), port));
                });
            }
            Reaction::Nothing => {}
        }
    }

    fn answer_beacon(
        &self,
        peer: PublicKey,
        now: SystemTime,
        send: impl FnOnce(&BeaconSockets, &[u8], u16),
    ) {
        let Some(pair) = self.pair(peer) else {
            return;
        };
        let key = BeaconKey::for_sender(&pair.secret, &self.identity.public());
        let datagram = key.seal(self.beacon(now, BeaconKind::Answer));
        send(
            &self.beacon_sockets,
            &datagram,
            beacon_port(&pair.secret, now),
        );
    }

    fn beacon(&self, now: SystemTime, kind: BeaconKind) -> Beacon {
        Beacon {
            sent_at: now,
            link_port: self.link_port,
            kind,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Reaction {
    Dial,
    AnswerBack,
    AnswerAtBeaconPort,
    Nothing,
}

#[derive(Clone, Copy)]
struct Sight {
    heard: Heard,
    kind: BeaconKind,
    elsewhere: bool,
    smaller_key: bool,
}

impl Sight {
    fn reaction(self) -> Reaction {
        if self.heard == Heard::OnSender {
            return Reaction::Dial;
        }
        if self.elsewhere && self.kind == BeaconKind::Announce {
            return Reaction::AnswerBack;
        }
        if self.smaller_key {
            return Reaction::Dial;
        }
        if self.kind == BeaconKind::Announce {
            return Reaction::AnswerAtBeaconPort;
        }
        Reaction::Nothing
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

#[cfg(test)]
mod tests {
    use super::*;

    const LISTENER: Heard = Heard::OnListener(41_000);

    fn sight(heard: Heard, kind: BeaconKind, elsewhere: bool, smaller_key: bool) -> Reaction {
        Sight {
            heard,
            kind,
            elsewhere,
            smaller_key,
        }
        .reaction()
    }

    #[test]
    fn on_one_network_the_smaller_key_dials_and_the_other_answers_at_the_beacon_port() {
        use BeaconKind::{Announce, Answer};
        assert_eq!(sight(LISTENER, Announce, false, true), Reaction::Dial);
        assert_eq!(sight(LISTENER, Answer, false, true), Reaction::Dial);
        assert_eq!(
            sight(LISTENER, Announce, false, false),
            Reaction::AnswerAtBeaconPort
        );
        assert_eq!(sight(LISTENER, Answer, false, false), Reaction::Nothing);
    }

    #[test]
    fn a_beacon_from_elsewhere_is_answered_back_whatever_the_keys() {
        use BeaconKind::{Announce, Answer};
        assert_eq!(sight(LISTENER, Announce, true, true), Reaction::AnswerBack);
        assert_eq!(sight(LISTENER, Announce, true, false), Reaction::AnswerBack);
        assert_eq!(sight(LISTENER, Answer, true, true), Reaction::Dial);
        assert_eq!(sight(LISTENER, Answer, true, false), Reaction::Nothing);
    }

    #[test]
    fn whoever_hears_an_answer_to_its_own_beacon_dials() {
        for kind in [BeaconKind::Announce, BeaconKind::Answer] {
            for elsewhere in [false, true] {
                for smaller_key in [false, true] {
                    assert_eq!(
                        sight(Heard::OnSender, kind, elsewhere, smaller_key),
                        Reaction::Dial
                    );
                }
            }
        }
    }
}
