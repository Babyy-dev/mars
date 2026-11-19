use std::fmt;
use std::str::FromStr;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use snow::params::DHChoice;
use snow::resolvers::CryptoResolver;
use snow::resolvers::DefaultResolver;

use crate::kdf::KEY_LEN;
use crate::random::random_bytes;

#[derive(Debug, thiserror::Error)]
pub enum KeyError {
    #[error("not base64")]
    NotBase64,
    #[error("a key is {KEY_LEN} bytes, this is {0}")]
    WrongLength(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PublicKey([u8; KEY_LEN]);

impl PublicKey {
    #[must_use]
    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

impl fmt::Display for PublicKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&URL_SAFE_NO_PAD.encode(self.0))
    }
}

impl fmt::Debug for PublicKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "PublicKey({self})")
    }
}

impl FromStr for PublicKey {
    type Err = KeyError;

    fn from_str(text: &str) -> Result<Self, KeyError> {
        let bytes = URL_SAFE_NO_PAD
            .decode(text)
            .map_err(|_| KeyError::NotBase64)?;
        let length = bytes.len();
        let key = bytes
            .try_into()
            .map_err(|_| KeyError::WrongLength(length))?;
        Ok(Self(key))
    }
}

pub struct Identity {
    private: [u8; KEY_LEN],
    public: PublicKey,
}

impl Identity {
    #[must_use]
    pub fn generate() -> Self {
        Self::from_private(random_bytes())
    }

    #[must_use]
    pub fn from_private(private: [u8; KEY_LEN]) -> Self {
        let mut curve = DefaultResolver
            .resolve_dh(&DHChoice::Curve25519)
            .expect("snow's default resolver has Curve25519");
        curve.set(&private);
        let public = curve
            .pubkey()
            .try_into()
            .expect("a Curve25519 public key is 32 bytes");
        Self {
            private,
            public: PublicKey(public),
        }
    }

    #[must_use]
    pub fn public(&self) -> PublicKey {
        self.public
    }

    #[must_use]
    pub fn private_bytes(&self) -> &[u8; KEY_LEN] {
        &self.private
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct PairSecret([u8; KEY_LEN]);

impl PairSecret {
    #[must_use]
    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct OneTimeSecret([u8; KEY_LEN]);

impl OneTimeSecret {
    #[must_use]
    pub fn generate() -> Self {
        Self(random_bytes())
    }

    #[must_use]
    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}
