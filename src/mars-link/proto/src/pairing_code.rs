use std::fmt;
use std::net::IpAddr;
use std::net::Ipv4Addr;
use std::net::Ipv6Addr;
use std::net::SocketAddr;
use std::str::FromStr;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use crate::kdf::KEY_LEN;
use crate::keys::OneTimeSecret;
use crate::keys::PublicKey;

const PREFIX: &str = "mars-link:1:";
const IPV4_TAG: u8 = 4;
const IPV6_TAG: u8 = 6;

#[derive(Debug, thiserror::Error)]
pub enum PairingCodeError {
    #[error("not a mars-link pairing code")]
    NotACode,
    #[error("the pairing code is cut short")]
    Truncated,
    #[error("an address of unknown kind {0}")]
    UnknownAddressKind(u8),
}

pub struct PairingCode {
    pub laptop: PublicKey,
    pub secret: OneTimeSecret,
    pub addresses: Vec<SocketAddr>,
}

impl fmt::Display for PairingCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut bytes = self.laptop.as_bytes().to_vec();
        bytes.extend_from_slice(self.secret.as_bytes());
        for address in &self.addresses {
            match address.ip() {
                IpAddr::V4(ip) => {
                    bytes.push(IPV4_TAG);
                    bytes.extend_from_slice(&ip.octets());
                }
                IpAddr::V6(ip) => {
                    bytes.push(IPV6_TAG);
                    bytes.extend_from_slice(&ip.octets());
                }
            }
            bytes.extend_from_slice(&address.port().to_be_bytes());
        }
        write!(formatter, "{PREFIX}{}", URL_SAFE_NO_PAD.encode(bytes))
    }
}

impl FromStr for PairingCode {
    type Err = PairingCodeError;

    fn from_str(text: &str) -> Result<Self, PairingCodeError> {
        let encoded = text
            .strip_prefix(PREFIX)
            .ok_or(PairingCodeError::NotACode)?;
        let bytes = URL_SAFE_NO_PAD
            .decode(encoded)
            .map_err(|_| PairingCodeError::NotACode)?;
        let mut reader = ByteReader { rest: &bytes };
        let laptop = PublicKey::from_bytes(reader.take()?);
        let secret = OneTimeSecret::from_bytes(reader.take::<KEY_LEN>()?);
        let mut addresses = Vec::new();
        while let Some(tag) = reader.next_byte() {
            let ip = match tag {
                IPV4_TAG => IpAddr::V4(Ipv4Addr::from(reader.take::<4>()?)),
                IPV6_TAG => IpAddr::V6(Ipv6Addr::from(reader.take::<16>()?)),
                unknown => return Err(PairingCodeError::UnknownAddressKind(unknown)),
            };
            let port = u16::from_be_bytes(reader.take()?);
            addresses.push(SocketAddr::new(ip, port));
        }
        Ok(Self {
            laptop,
            secret,
            addresses,
        })
    }
}

struct ByteReader<'bytes> {
    rest: &'bytes [u8],
}

impl ByteReader<'_> {
    fn next_byte(&mut self) -> Option<u8> {
        let (&first, rest) = self.rest.split_first()?;
        self.rest = rest;
        Some(first)
    }

    fn take<const N: usize>(&mut self) -> Result<[u8; N], PairingCodeError> {
        let (taken, rest) = self
            .rest
            .split_first_chunk()
            .ok_or(PairingCodeError::Truncated)?;
        self.rest = rest;
        Ok(*taken)
    }
}
