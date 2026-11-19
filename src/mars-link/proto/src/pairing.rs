use snow::Builder;
use snow::HandshakeState;

use crate::kdf::KEY_LEN;
use crate::kdf::derive_key;
use crate::keys::Identity;
use crate::keys::OneTimeSecret;
use crate::keys::PairSecret;
use crate::keys::PublicKey;
use crate::pairing_code::PairingCode;
use crate::random::random_bytes;

const PATTERN: &str = "Noise_IKpsk1_25519_ChaChaPoly_BLAKE2s";
const PROLOGUE: &[u8] = b"mars-link pairing 1";
const PAIR_SECRET_LABEL: &[u8] = b"mars-link pair secret";
const MAX_NAME_LEN: usize = 64;
const MAX_MESSAGE_LEN: usize = 512;

#[derive(Debug, thiserror::Error)]
pub enum PairingError {
    #[error("not sealed with this pairing code")]
    Rejected,
    #[error("the pairing message carries no name")]
    Malformed,
}

pub struct Paired {
    pub peer: PublicKey,
    pub peer_name: String,
    pub secret: PairSecret,
}

pub struct Joining {
    handshake: HandshakeState,
    contribution: [u8; KEY_LEN],
}

impl Joining {
    #[must_use]
    pub fn start(me: &Identity, code: &PairingCode, name: &str) -> (Self, Vec<u8>) {
        let mut handshake = builder(me, &code.secret)
            .remote_public_key(code.laptop.as_bytes())
            .and_then(Builder::build_initiator)
            .expect("IK with the laptop's key builds an initiator");
        let contribution = random_bytes();
        let message = write(&mut handshake, &contribution, name);
        (
            Self {
                handshake,
                contribution,
            },
            message,
        )
    }

    pub fn finish(mut self, reply: &[u8]) -> Result<Paired, PairingError> {
        let (laptop_contribution, laptop_name) = read(&mut self.handshake, reply)?;
        let laptop = remote_key(&self.handshake);
        Ok(Paired {
            peer: laptop,
            peer_name: laptop_name,
            secret: pair_secret(&self.handshake, &self.contribution, &laptop_contribution),
        })
    }
}

pub struct JoinRequest {
    handshake: HandshakeState,
    device: PublicKey,
    device_name: String,
    device_contribution: [u8; KEY_LEN],
}

impl JoinRequest {
    pub fn read(
        me: &Identity,
        secret: &OneTimeSecret,
        message: &[u8],
    ) -> Result<Self, PairingError> {
        let mut handshake = builder(me, secret)
            .build_responder()
            .expect("IK with a local key builds a responder");
        let (device_contribution, device_name) = read(&mut handshake, message)?;
        Ok(Self {
            device: remote_key(&handshake),
            handshake,
            device_name,
            device_contribution,
        })
    }

    #[must_use]
    pub fn device(&self) -> PublicKey {
        self.device
    }

    #[must_use]
    pub fn device_name(&self) -> &str {
        &self.device_name
    }

    #[must_use]
    pub fn accept(mut self, laptop_name: &str) -> (Vec<u8>, Paired) {
        let contribution = random_bytes();
        let reply = write(&mut self.handshake, &contribution, laptop_name);
        let paired = Paired {
            peer: self.device,
            secret: pair_secret(&self.handshake, &self.device_contribution, &contribution),
            peer_name: self.device_name,
        };
        (reply, paired)
    }
}

fn builder<'keys>(me: &'keys Identity, secret: &'keys OneTimeSecret) -> Builder<'keys> {
    Builder::new(
        PATTERN
            .parse()
            .expect("the pairing pattern is a valid Noise name"),
    )
    .local_private_key(me.private_bytes())
    .and_then(|builder| builder.psk(1, secret.as_bytes()))
    .and_then(|builder| builder.prologue(PROLOGUE))
    .expect("a 32-byte key and a short prologue are accepted")
}

fn write(handshake: &mut HandshakeState, contribution: &[u8; KEY_LEN], name: &str) -> Vec<u8> {
    let mut payload = contribution.to_vec();
    payload.extend_from_slice(shortened(name).as_bytes());
    let mut message = vec![0; MAX_MESSAGE_LEN];
    let written = handshake
        .write_message(&payload, &mut message)
        .expect("a contribution and a short name fit one message");
    message.truncate(written);
    message
}

fn read(
    handshake: &mut HandshakeState,
    message: &[u8],
) -> Result<([u8; KEY_LEN], String), PairingError> {
    let mut payload = vec![0; MAX_MESSAGE_LEN];
    let length = handshake
        .read_message(message, &mut payload)
        .map_err(|_| PairingError::Rejected)?;
    payload.truncate(length);
    if payload.len() < KEY_LEN {
        return Err(PairingError::Malformed);
    }
    let name = payload.split_off(KEY_LEN);
    let contribution = payload
        .try_into()
        .expect("the payload was cut to exactly one contribution");
    let name = String::from_utf8(name).map_err(|_| PairingError::Malformed)?;
    Ok((contribution, name))
}

fn shortened(name: &str) -> &str {
    let mut end = name.len().min(MAX_NAME_LEN);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    &name[..end]
}

fn remote_key(handshake: &HandshakeState) -> PublicKey {
    let key = handshake
        .get_remote_static()
        .expect("IK carries the device's key in its first message");
    PublicKey::from_bytes(key.try_into().expect("a Curve25519 key is 32 bytes"))
}

fn pair_secret(
    handshake: &HandshakeState,
    device_contribution: &[u8; KEY_LEN],
    laptop_contribution: &[u8; KEY_LEN],
) -> PairSecret {
    let mut contributions = device_contribution.to_vec();
    contributions.extend_from_slice(laptop_contribution);
    PairSecret::from_bytes(derive_key(
        &contributions,
        Some(handshake.get_handshake_hash()),
        &[PAIR_SECRET_LABEL],
    ))
}
