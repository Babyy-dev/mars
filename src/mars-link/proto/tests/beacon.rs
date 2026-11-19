use std::collections::HashSet;
use std::time::Duration;
use std::time::SystemTime;

use mars_link_proto::Beacon;
use mars_link_proto::BeaconInbox;
use mars_link_proto::BeaconKey;
use mars_link_proto::BeaconKind;
use mars_link_proto::Identity;
use mars_link_proto::LINK_PORTS;
use mars_link_proto::PairSecret;
use mars_link_proto::PeerBeaconKey;
use mars_link_proto::beacon_port;

const DAY: Duration = Duration::from_hours(24);

fn beacon(sent_at: SystemTime) -> Beacon {
    Beacon {
        sent_at,
        link_port: 40_123,
        kind: BeaconKind::Announce,
    }
}

fn device_keys(device: &Identity, secret: &PairSecret) -> [PeerBeaconKey; 1] {
    [PeerBeaconKey {
        peer: device.public(),
        key: BeaconKey::for_sender(secret, &device.public()),
    }]
}

#[test]
fn a_fresh_beacon_opens_once_with_its_sender() {
    let device = Identity::generate();
    let secret = PairSecret::from_bytes([3; 32]);
    let now = SystemTime::now();
    let datagram = BeaconKey::for_sender(&secret, &device.public()).seal(beacon(now));
    let keys = device_keys(&device, &secret);
    let mut inbox = BeaconInbox::default();

    let received = inbox.accept(&datagram, &keys, now).unwrap();
    assert_eq!(received.from, device.public());
    assert_eq!(received.beacon.link_port, 40_123);
    assert_eq!(received.beacon.kind, BeaconKind::Announce);
    assert!(inbox.accept(&datagram, &keys, now).is_none());
}

#[test]
fn a_beacon_does_not_open_with_the_other_directions_key() {
    let laptop = Identity::generate();
    let device = Identity::generate();
    let secret = PairSecret::from_bytes([3; 32]);
    let now = SystemTime::now();
    let from_laptop = BeaconKey::for_sender(&secret, &laptop.public()).seal(beacon(now));

    let mut inbox = BeaconInbox::default();
    assert!(
        inbox
            .accept(&from_laptop, &device_keys(&device, &secret), now)
            .is_none()
    );
}

#[test]
fn a_beacon_older_or_newer_than_two_minutes_is_ignored() {
    let device = Identity::generate();
    let secret = PairSecret::from_bytes([3; 32]);
    let key = BeaconKey::for_sender(&secret, &device.public());
    let now = SystemTime::now();
    let keys = device_keys(&device, &secret);
    let mut inbox = BeaconInbox::default();

    let stale = key.seal(beacon(now - Duration::from_secs(121)));
    let early = key.seal(beacon(now + Duration::from_secs(121)));
    let edge = key.seal(beacon(now - Duration::from_secs(119)));
    assert!(inbox.accept(&stale, &keys, now).is_none());
    assert!(inbox.accept(&early, &keys, now).is_none());
    assert!(inbox.accept(&edge, &keys, now).is_some());
}

#[test]
fn beacons_vary_in_length_and_never_repeat_bytes() {
    let device = Identity::generate();
    let secret = PairSecret::from_bytes([3; 32]);
    let key = BeaconKey::for_sender(&secret, &device.public());
    let now = SystemTime::now();
    let datagrams: Vec<Vec<u8>> = (0..200).map(|_| key.seal(beacon(now))).collect();

    let lengths: HashSet<usize> = datagrams.iter().map(Vec::len).collect();
    assert!(lengths.len() > 20);
    assert!(lengths.iter().all(|length| (52..=116).contains(length)));
    let prefixes: HashSet<&[u8]> = datagrams.iter().map(|datagram| &datagram[..52]).collect();
    assert_eq!(prefixes.len(), datagrams.len());
}

#[test]
fn the_beacon_port_is_shared_by_a_pair_and_moves_with_the_day() {
    let secret = PairSecret::from_bytes([3; 32]);
    let other = PairSecret::from_bytes([4; 32]);
    let today = SystemTime::UNIX_EPOCH + DAY * 20_000;

    let port = beacon_port(&secret, today);
    assert!(LINK_PORTS.contains(&port));
    assert_eq!(port, beacon_port(&secret, today + Duration::from_hours(3)));
    let ports_over_a_week: HashSet<u16> = (0..7)
        .map(|day| beacon_port(&secret, today + DAY * day))
        .collect();
    assert!(ports_over_a_week.len() > 1);
    assert_ne!(port, beacon_port(&other, today));
}
