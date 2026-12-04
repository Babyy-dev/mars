use std::collections::HashMap;
use std::net::IpAddr;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use chacha20poly1305::KeyInit;
use chacha20poly1305::XChaCha20Poly1305;
use chacha20poly1305::XNonce;
use chacha20poly1305::aead::Aead;
use chacha20poly1305::aead::Payload;

use crate::kdf::KEY_LEN;
use crate::kdf::derive_key;
use crate::keys::OneTimeSecret;
use crate::keys::PairSecret;
use crate::keys::PublicKey;
use crate::ports::LINK_PORTS;
use crate::random::random_bytes;

const NONCE_LEN: usize = 24;
const BODY_LEN: usize = 12;
const TAG_LEN: usize = 16;
const SEALED_LEN: usize = NONCE_LEN + BODY_LEN + TAG_LEN;
const MAX_PADDING_LEN: u8 = 64;
const FRESH_FOR: Duration = Duration::from_mins(2);
const ANSWER_FLAG: u16 = 1;
const SECONDS_PER_DAY: u64 = 86_400;
const KEY_LABEL: &[u8] = b"mars-link beacon";
const PORT_LABEL: &[u8] = b"mars-link beacon port";
const PAIRING_KEY_LABEL: &[u8] = b"mars-link pairing beacon";
const PAIRING_PORT_LABEL: &[u8] = b"mars-link pairing beacon port";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PairingSide {
    Laptop,
    Device,
}

impl PairingSide {
    #[must_use]
    pub fn other(self) -> Self {
        match self {
            Self::Laptop => Self::Device,
            Self::Device => Self::Laptop,
        }
    }

    fn label(self) -> &'static [u8] {
        match self {
            Self::Laptop => b"laptop",
            Self::Device => b"device",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BeaconKind {
    Announce,
    Answer,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Beacon {
    pub sent_at: SystemTime,
    pub link_port: u16,
    pub kind: BeaconKind,
}

impl Beacon {
    fn to_body(self) -> [u8; BODY_LEN] {
        let millis = self
            .sent_at
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let flags = match self.kind {
            BeaconKind::Announce => 0,
            BeaconKind::Answer => ANSWER_FLAG,
        };
        let mut body = [0; BODY_LEN];
        body[..8].copy_from_slice(&u64::try_from(millis).unwrap_or(u64::MAX).to_be_bytes());
        body[8..10].copy_from_slice(&self.link_port.to_be_bytes());
        body[10..].copy_from_slice(&flags.to_be_bytes());
        body
    }

    fn from_body(body: &[u8]) -> Option<Self> {
        let (millis, rest) = body.split_first_chunk::<8>()?;
        let (port, rest) = rest.split_first_chunk::<2>()?;
        let flags = u16::from_be_bytes(*rest.first_chunk::<2>()?);
        let sent_at = UNIX_EPOCH.checked_add(Duration::from_millis(u64::from_be_bytes(*millis)))?;
        let kind = if flags & ANSWER_FLAG == 0 {
            BeaconKind::Announce
        } else {
            BeaconKind::Answer
        };
        Some(Self {
            sent_at,
            link_port: u16::from_be_bytes(*port),
            kind,
        })
    }
}

pub struct BeaconKey {
    cipher: XChaCha20Poly1305,
}

impl BeaconKey {
    #[must_use]
    pub fn for_sender(secret: &PairSecret, sender: &PublicKey) -> Self {
        Self::from_key(derive_key(
            secret.as_bytes(),
            None,
            &[KEY_LABEL, sender.as_bytes()],
        ))
    }

    #[must_use]
    pub fn for_pairing(secret: &OneTimeSecret, sender: PairingSide) -> Self {
        Self::from_key(derive_key(
            secret.as_bytes(),
            None,
            &[PAIRING_KEY_LABEL, sender.label()],
        ))
    }

    fn from_key(key: [u8; KEY_LEN]) -> Self {
        Self {
            cipher: XChaCha20Poly1305::new(&key.into()),
        }
    }

    #[must_use]
    pub fn seal(&self, beacon: Beacon) -> Vec<u8> {
        self.seal_with(beacon, &[])
    }

    #[must_use]
    pub fn seal_to(&self, beacon: Beacon, to: IpAddr) -> Vec<u8> {
        self.seal_with(beacon, &address_bytes(to))
    }

    fn seal_with(&self, beacon: Beacon, aad: &[u8]) -> Vec<u8> {
        let nonce: [u8; NONCE_LEN] = random_bytes();
        let body = beacon.to_body();
        let sealed_body = self
            .cipher
            .encrypt(XNonce::from_slice(&nonce), Payload { msg: &body, aad })
            .expect("XChaCha20-Poly1305 seals any short body");
        let padding_len = random_bytes::<1>()[0] % (MAX_PADDING_LEN + 1);
        let padding = random_bytes::<{ MAX_PADDING_LEN as usize }>();
        let mut datagram = Vec::with_capacity(SEALED_LEN + usize::from(padding_len));
        datagram.extend_from_slice(&nonce);
        datagram.extend_from_slice(&sealed_body);
        datagram.extend_from_slice(&padding[..usize::from(padding_len)]);
        datagram
    }

    fn open(&self, datagram: &[u8]) -> Option<([u8; NONCE_LEN], Beacon)> {
        self.open_with(datagram, &[])
    }

    fn open_with(&self, datagram: &[u8], aad: &[u8]) -> Option<([u8; NONCE_LEN], Beacon)> {
        let (nonce, rest) = datagram.split_first_chunk::<NONCE_LEN>()?;
        let sealed_body = rest.get(..BODY_LEN + TAG_LEN)?;
        let body = self
            .cipher
            .decrypt(
                XNonce::from_slice(nonce),
                Payload {
                    msg: sealed_body,
                    aad,
                },
            )
            .ok()?;
        Some((*nonce, Beacon::from_body(&body)?))
    }
}

pub struct PeerBeaconKey {
    pub peer: PublicKey,
    pub key: BeaconKey,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ReceivedBeacon {
    pub from: PublicKey,
    pub beacon: Beacon,
}

#[derive(Default)]
pub struct BeaconInbox {
    seen: HashMap<[u8; NONCE_LEN], SystemTime>,
}

impl BeaconInbox {
    pub fn accept(
        &mut self,
        datagram: &[u8],
        keys: &[PeerBeaconKey],
        now: SystemTime,
    ) -> Option<ReceivedBeacon> {
        let (from, nonce, beacon) = keys.iter().find_map(|peer_key| {
            let (nonce, beacon) = peer_key.key.open(datagram)?;
            Some((peer_key.peer, nonce, beacon))
        })?;
        self.take_fresh(nonce, beacon, now)
            .then_some(ReceivedBeacon { from, beacon })
    }

    pub fn accept_sealed_with(
        &mut self,
        datagram: &[u8],
        key: &BeaconKey,
        now: SystemTime,
    ) -> Option<Beacon> {
        let (nonce, beacon) = key.open(datagram)?;
        self.take_fresh(nonce, beacon, now).then_some(beacon)
    }

    pub fn accept_addressed_to(
        &mut self,
        datagram: &[u8],
        key: &BeaconKey,
        candidates: &[IpAddr],
        now: SystemTime,
    ) -> Option<(Beacon, IpAddr)> {
        let (nonce, beacon, address) = candidates.iter().find_map(|&address| {
            let (nonce, beacon) = key.open_with(datagram, &address_bytes(address))?;
            Some((nonce, beacon, address))
        })?;
        self.take_fresh(nonce, beacon, now)
            .then_some((beacon, address))
    }

    fn take_fresh(&mut self, nonce: [u8; NONCE_LEN], beacon: Beacon, now: SystemTime) -> bool {
        self.seen.retain(|_, sent_at| is_fresh(*sent_at, now));
        if !is_fresh(beacon.sent_at, now) || self.seen.contains_key(&nonce) {
            return false;
        }
        self.seen.insert(nonce, beacon.sent_at);
        true
    }
}

#[must_use]
pub fn beacon_port(secret: &PairSecret, at: SystemTime) -> u16 {
    let day = at.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() / SECONDS_PER_DAY;
    port_from(&derive_key(
        secret.as_bytes(),
        None,
        &[PORT_LABEL, &day.to_be_bytes()],
    ))
}

#[must_use]
pub fn pairing_beacon_port(secret: &OneTimeSecret) -> u16 {
    port_from(&derive_key(secret.as_bytes(), None, &[PAIRING_PORT_LABEL]))
}

fn port_from(derived: &[u8; KEY_LEN]) -> u16 {
    LINK_PORTS.start() + u16::from_be_bytes([derived[0], derived[1]]) % port_count()
}

fn address_bytes(address: IpAddr) -> Vec<u8> {
    match address {
        IpAddr::V4(address) => address.octets().to_vec(),
        IpAddr::V6(address) => address.octets().to_vec(),
    }
}

fn is_fresh(sent_at: SystemTime, now: SystemTime) -> bool {
    let gap = now
        .duration_since(sent_at)
        .unwrap_or_else(|future| future.duration());
    gap <= FRESH_FOR
}

fn port_count() -> u16 {
    LINK_PORTS.end() - LINK_PORTS.start() + 1
}
