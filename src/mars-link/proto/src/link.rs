use std::time::SystemTime;

use snow::Builder;
use snow::HandshakeState;

use crate::keys::Identity;
use crate::keys::PairSecret;
use crate::keys::PublicKey;
use crate::session::Session;
use crate::timestamp::TIMESTAMP_LEN;
use crate::timestamp::Timestamp;

const PATTERN: &str = "Noise_KKpsk0_25519_ChaChaPoly_BLAKE2s";
const PROLOGUE: &[u8] = b"mars-link link 1";
const EPHEMERAL_LEN: usize = 32;
const TAG_LEN: usize = 16;
const INITIATION_LEN: usize = EPHEMERAL_LEN + TIMESTAMP_LEN + TAG_LEN;
const REPLY_LEN: usize = EPHEMERAL_LEN + TAG_LEN;

#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    #[error("no paired device sealed this")]
    Unrecognised,
    #[error("no newer than the last initiation accepted from this device")]
    Replayed,
}

pub struct KnownPeer<'pairs> {
    pub key: PublicKey,
    pub secret: &'pairs PairSecret,
    pub last_accepted: Option<Timestamp>,
}

pub struct Answered {
    pub peer: PublicKey,
    pub sent_at: Timestamp,
    pub reply: Vec<u8>,
    pub session: Session,
}

pub struct Dialing {
    handshake: HandshakeState,
}

impl Dialing {
    #[must_use]
    pub fn start(
        me: &Identity,
        peer: &PublicKey,
        secret: &PairSecret,
        now: SystemTime,
    ) -> (Self, Vec<u8>) {
        let mut handshake = builder(me, peer, secret)
            .build_initiator()
            .expect("KK with a local and a remote key builds an initiator");
        let mut initiation = vec![0; INITIATION_LEN];
        let written = handshake
            .write_message(Timestamp::at(now).as_bytes(), &mut initiation)
            .expect("the initiation fits its buffer");
        initiation.truncate(written);
        (Self { handshake }, initiation)
    }

    pub fn finish(mut self, reply: &[u8]) -> Result<Session, LinkError> {
        let mut payload = [0; REPLY_LEN];
        self.handshake
            .read_message(reply, &mut payload)
            .map_err(|_| LinkError::Unrecognised)?;
        Ok(Session::new(
            self.handshake
                .into_stateless_transport_mode()
                .expect("KK is complete after two messages"),
        ))
    }
}

pub fn answer(
    me: &Identity,
    peers: &[KnownPeer<'_>],
    initiation: &[u8],
) -> Result<Answered, LinkError> {
    for peer in peers {
        let mut handshake = builder(me, &peer.key, peer.secret)
            .build_responder()
            .expect("KK with a local and a remote key builds a responder");
        let mut payload = [0; INITIATION_LEN];
        let Ok(length) = handshake.read_message(initiation, &mut payload) else {
            continue;
        };
        let sent_at = <[u8; TIMESTAMP_LEN]>::try_from(&payload[..length])
            .map(Timestamp::from_bytes)
            .map_err(|_| LinkError::Unrecognised)?;
        if peer.last_accepted.is_some_and(|last| sent_at <= last) {
            return Err(LinkError::Replayed);
        }
        let mut reply = vec![0; REPLY_LEN];
        let written = handshake
            .write_message(&[], &mut reply)
            .expect("the reply fits its buffer");
        reply.truncate(written);
        let transport = handshake
            .into_stateless_transport_mode()
            .expect("KK is complete after two messages");
        return Ok(Answered {
            peer: peer.key,
            sent_at,
            reply,
            session: Session::new(transport),
        });
    }
    Err(LinkError::Unrecognised)
}

fn builder<'keys>(
    me: &'keys Identity,
    peer: &'keys PublicKey,
    secret: &'keys PairSecret,
) -> Builder<'keys> {
    Builder::new(
        PATTERN
            .parse()
            .expect("the link pattern is a valid Noise name"),
    )
    .local_private_key(me.private_bytes())
    .and_then(|builder| builder.remote_public_key(peer.as_bytes()))
    .and_then(|builder| builder.psk(0, secret.as_bytes()))
    .and_then(|builder| builder.prologue(PROLOGUE))
    .expect("32-byte keys and a short prologue are accepted")
}
