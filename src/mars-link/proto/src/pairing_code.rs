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
const GROUP_TAG: u8 = b'g';

#[derive(Debug, thiserror::Error)]
pub enum PairingCodeError {
    #[error("not a mars-link pairing code")]
    NotACode,
    #[error("the pairing code is cut short")]
    Truncated,
    #[error("an entry of unknown kind {0}")]
    UnknownEntry(u8),
    #[error("the direct group's name or passphrase is not text")]
    NotText,
}

pub struct PairingCode {
    pub laptop: PublicKey,
    pub secret: OneTimeSecret,
    pub addresses: Vec<SocketAddr>,
    pub group: Option<DirectGroup>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectGroup {
    pub name: String,
    pub passphrase: String,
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
        if let Some(group) = &self.group {
            bytes.push(GROUP_TAG);
            for text in [&group.name, &group.passphrase] {
                let length = u8::try_from(text.len()).expect("a group name or passphrase is short");
                bytes.push(length);
                bytes.extend_from_slice(text.as_bytes());
            }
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
        let mut group = None;
        while let Some(tag) = reader.next_byte() {
            let ip = match tag {
                IPV4_TAG => IpAddr::V4(Ipv4Addr::from(reader.take::<4>()?)),
                IPV6_TAG => IpAddr::V6(Ipv6Addr::from(reader.take::<16>()?)),
                GROUP_TAG => {
                    group = Some(DirectGroup {
                        name: reader.text()?,
                        passphrase: reader.text()?,
                    });
                    continue;
                }
                unknown => return Err(PairingCodeError::UnknownEntry(unknown)),
            };
            let port = u16::from_be_bytes(reader.take()?);
            addresses.push(SocketAddr::new(ip, port));
        }
        Ok(Self {
            laptop,
            secret,
            addresses,
            group,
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

    fn text(&mut self) -> Result<String, PairingCodeError> {
        let length = usize::from(self.next_byte().ok_or(PairingCodeError::Truncated)?);
        let (text, rest) = self
            .rest
            .split_at_checked(length)
            .ok_or(PairingCodeError::Truncated)?;
        self.rest = rest;
        String::from_utf8(text.to_vec()).map_err(|_| PairingCodeError::NotText)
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
