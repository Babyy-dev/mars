use std::net::IpAddr;
use std::sync::Arc;
use std::time::SystemTime;

use mars_link_proto::Beacon;
use mars_link_proto::BeaconInbox;
use mars_link_proto::BeaconKey;
use mars_link_proto::BeaconKind;
use mars_link_proto::OneTimeSecret;
use mars_link_proto::PairingSide;
use mars_link_proto::pairing_beacon_port;

use crate::beacon_sockets::Sweeping;

struct PairingKeys {
    sealing: Arc<BeaconKey>,
    opening: BeaconKey,
    inbox: BeaconInbox,
    port: u16,
}

impl PairingKeys {
    fn new(secret: &OneTimeSecret, me: PairingSide) -> Self {
        Self {
            sealing: Arc::new(BeaconKey::for_pairing(secret, me)),
            opening: BeaconKey::for_pairing(secret, me.other()),
            inbox: BeaconInbox::default(),
            port: pairing_beacon_port(secret),
        }
    }

    fn beacon(sent_at: SystemTime, link_port: u16, kind: BeaconKind) -> Beacon {
        Beacon {
            sent_at,
            link_port,
            kind,
        }
    }
}

pub(crate) struct LaptopPairingBeacons(PairingKeys);

impl LaptopPairingBeacons {
    pub(crate) fn new(secret: &OneTimeSecret) -> Self {
        Self(PairingKeys::new(secret, PairingSide::Laptop))
    }

    pub(crate) fn port(&self) -> u16 {
        self.0.port
    }

    pub(crate) fn announce(&self, now: SystemTime, tcp_port: u16) -> Sweeping {
        Sweeping::AddressedTo(
            Arc::clone(&self.0.sealing),
            PairingKeys::beacon(now, tcp_port, BeaconKind::Announce),
        )
    }

    pub(crate) fn hear_answer(&mut self, datagram: &[u8], now: SystemTime) -> Option<Beacon> {
        let keys = &mut self.0;
        keys.inbox
            .accept_sealed_with(datagram, &keys.opening, now)
            .filter(|answer| answer.kind == BeaconKind::Answer)
    }
}

pub(crate) struct DevicePairingBeacons(PairingKeys);

impl DevicePairingBeacons {
    pub(crate) fn new(secret: &OneTimeSecret) -> Self {
        Self(PairingKeys::new(secret, PairingSide::Device))
    }

    pub(crate) fn port(&self) -> u16 {
        self.0.port
    }

    pub(crate) fn hear_announce(
        &mut self,
        datagram: &[u8],
        mine: &[IpAddr],
        now: SystemTime,
    ) -> bool {
        let keys = &mut self.0;
        keys.inbox
            .accept_addressed_to(datagram, &keys.opening, mine, now)
            .is_some_and(|(announce, _)| announce.kind == BeaconKind::Announce)
    }

    pub(crate) fn answer(&self, now: SystemTime, tcp_port: u16) -> Vec<u8> {
        self.0
            .sealing
            .seal(PairingKeys::beacon(now, tcp_port, BeaconKind::Answer))
    }
}
