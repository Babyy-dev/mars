#![expect(clippy::unwrap_used, reason = "tests stop at the first surprise")]

use std::thread;
use std::time::Duration;
use std::time::SystemTime;

use mars_link_proto::Dialing;
use mars_link_proto::Identity;
use mars_link_proto::KnownPeer;
use mars_link_proto::LinkError;
use mars_link_proto::PairSecret;
use mars_link_proto::RecordReader;
use mars_link_proto::Session;
use mars_link_proto::answer;

struct Pair {
    laptop: Identity,
    device: Identity,
    secret: PairSecret,
}

fn pair() -> Pair {
    Pair {
        laptop: Identity::generate(),
        device: Identity::generate(),
        secret: PairSecret::from_bytes([7; 32]),
    }
}

fn link(pair: &Pair) -> (Session, Session) {
    let (dialing, initiation) = Dialing::start(
        &pair.device,
        &pair.laptop.public(),
        &pair.secret,
        SystemTime::now(),
    );
    let peers = [KnownPeer {
        key: pair.device.public(),
        secret: &pair.secret,
        last_accepted: None,
    }];
    let answered = answer(&pair.laptop, &peers, &initiation).unwrap();
    let device_session = dialing.finish(&answered.reply).unwrap();
    (device_session, answered.session)
}

fn deliver(bytes: &[u8], session: &mut Session) -> Vec<Vec<u8>> {
    let mut reader = RecordReader::default();
    let mut messages = Vec::new();
    for byte in bytes {
        reader.push(&[*byte]);
        while let Some(record) = reader.next_record() {
            if let Some(message) = session.opener.open(&record).unwrap() {
                messages.push(message);
            }
        }
    }
    messages
}

#[test]
fn initiation_and_reply_are_the_sizes_the_trial_measured() {
    let pair = pair();
    let (_, initiation) = Dialing::start(
        &pair.device,
        &pair.laptop.public(),
        &pair.secret,
        SystemTime::now(),
    );
    let peers = [KnownPeer {
        key: pair.device.public(),
        secret: &pair.secret,
        last_accepted: None,
    }];
    let answered = answer(&pair.laptop, &peers, &initiation).unwrap();
    assert_eq!(initiation.len(), 60);
    assert_eq!(answered.reply.len(), 48);
}

#[test]
fn both_directions_carry_messages_of_any_size_byte_by_byte() {
    let pair = pair();
    let (mut device, mut laptop) = link(&pair);
    let large: Vec<u8> = (0..200_000_u32).map(|n| n.to_le_bytes()[0]).collect();
    let sent = [b"hello".to_vec(), Vec::new(), large];

    let mut wire = Vec::new();
    for message in &sent {
        wire.extend(device.sealer.seal(message));
    }
    assert_eq!(deliver(&wire, &mut laptop), sent);

    let reply = laptop.sealer.seal(b"back");
    assert_eq!(deliver(&reply, &mut device), [b"back".to_vec()]);
}

#[test]
fn the_answerer_finds_the_dialer_among_several_pairs() {
    let laptop = Identity::generate();
    let devices: Vec<(Identity, PairSecret)> = (1..=3)
        .map(|n| (Identity::generate(), PairSecret::from_bytes([n; 32])))
        .collect();
    let peers: Vec<KnownPeer<'_>> = devices
        .iter()
        .map(|(identity, secret)| KnownPeer {
            key: identity.public(),
            secret,
            last_accepted: None,
        })
        .collect();
    let (dialer, secret) = &devices[2];
    let (_, initiation) = Dialing::start(dialer, &laptop.public(), secret, SystemTime::now());

    let answered = answer(&laptop, &peers, &initiation).unwrap();
    assert_eq!(answered.peer, dialer.public());
}

#[test]
fn a_wrong_pair_secret_is_not_recognised() {
    let pair = pair();
    let wrong = PairSecret::from_bytes([8; 32]);
    let (_, initiation) = Dialing::start(
        &pair.device,
        &pair.laptop.public(),
        &wrong,
        SystemTime::now(),
    );
    let peers = [KnownPeer {
        key: pair.device.public(),
        secret: &pair.secret,
        last_accepted: None,
    }];
    assert!(matches!(
        answer(&pair.laptop, &peers, &initiation),
        Err(LinkError::Unrecognised)
    ));
}

#[test]
fn a_replayed_or_older_initiation_is_refused() {
    let pair = pair();
    let now = SystemTime::now();
    let (_, initiation) = Dialing::start(&pair.device, &pair.laptop.public(), &pair.secret, now);
    let mut peers = [KnownPeer {
        key: pair.device.public(),
        secret: &pair.secret,
        last_accepted: None,
    }];
    let first = answer(&pair.laptop, &peers, &initiation).unwrap();
    peers[0].last_accepted = Some(first.sent_at);
    assert!(matches!(
        answer(&pair.laptop, &peers, &initiation),
        Err(LinkError::Replayed)
    ));

    let earlier = now - Duration::from_secs(1);
    let (_, older) = Dialing::start(&pair.device, &pair.laptop.public(), &pair.secret, earlier);
    assert!(matches!(
        answer(&pair.laptop, &peers, &older),
        Err(LinkError::Replayed)
    ));
}

#[test]
fn a_tampered_record_is_refused() {
    let pair = pair();
    let (mut device, mut laptop) = link(&pair);
    let mut wire = device.sealer.seal(b"payload");
    let last = wire.len() - 1;
    wire[last] ^= 1;
    let mut reader = RecordReader::default();
    reader.push(&wire);
    let record = reader.next_record().unwrap();
    assert!(laptop.opener.open(&record).is_err());
}

#[test]
fn sealer_and_opener_work_from_separate_threads() {
    let pair = pair();
    let (device, mut laptop) = link(&pair);
    let mut sealer = device.sealer;
    let wire = thread::spawn(move || sealer.seal(b"across threads"))
        .join()
        .unwrap();
    assert_eq!(deliver(&wire, &mut laptop), [b"across threads".to_vec()]);
}
