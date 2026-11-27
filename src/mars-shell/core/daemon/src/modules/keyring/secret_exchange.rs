use aes::Aes128;
use cbc::Encryptor;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockModeEncrypt, KeyIvInit};
use hkdf::Hkdf;
use num_bigint::BigUint;
use sha2::Sha256;
use thiserror::Error;

use crate::util::base64;

const SECTION: &str = "[sx-aes-1]";
const GENERATOR: u32 = 2;
const PRIME_HEX: &[u8] = b"\
ffffffffffffffffc90fdaa22168c234c4c6628b80dc1cd129024e088a67cc74\
020bbea63b139b22514a08798e3404ddef9519b3cd3a431b302b0a6df25f1437\
4fe1356d6d51c245e485b576625e7ec6f44c42e9a637ed6b0bff5cb6f406b7ed\
ee386bfb5a899fa5ae9f24117c4b1fe649286651ece45b3dc2007cb8a163bf05\
98da48361c55d39a69163fa8fd24cf5f83655d23dca3ad961c62f356208552bb\
9ed529077096966d670c354e4abc9804f1746c08ca237327ffffffffffffffff";
const PRIME_BYTES: usize = 192;
const KEY_BYTES: usize = 16;
const IV_BYTES: usize = 16;

#[derive(Debug, Error)]
pub(super) enum ExchangeError {
    #[error("the exchange isn't sx-aes-1")]
    NotOurProtocol,
    #[error("the exchange has no usable public key")]
    NoPublicKey,
    #[error("no randomness from the kernel: {0}")]
    NoRandomness(rustix::io::Errno),
}

pub(super) struct SecretExchange {
    prime: BigUint,
    private: BigUint,
    public: Vec<u8>,
    transport_key: Option<[u8; KEY_BYTES]>,
}

impl SecretExchange {
    pub(super) fn new() -> Result<SecretExchange, ExchangeError> {
        let prime = BigUint::parse_bytes(PRIME_HEX, 16).expect("the RFC 3526 prime is valid hex");
        let private = BigUint::from_bytes_be(&random_bytes::<PRIME_BYTES>()?) % &prime;
        let public = BigUint::from(GENERATOR)
            .modpow(&private, &prime)
            .to_bytes_be();
        Ok(SecretExchange {
            prime,
            private,
            public,
            transport_key: None,
        })
    }

    #[must_use]
    pub(super) fn begin(&self) -> String {
        format!("{SECTION}\npublic={}\n", base64::encode(&self.public))
    }

    pub(super) fn receive(&mut self, exchange: &str) -> Result<(), ExchangeError> {
        let peer = peer_public(exchange)?;
        let peer = BigUint::from_bytes_be(&peer);
        if peer <= BigUint::from(1_u32) || peer >= &self.prime - 1_u32 {
            return Err(ExchangeError::NoPublicKey);
        }
        let shared = peer.modpow(&self.private, &self.prime).to_bytes_be();
        let mut padded = vec![0_u8; PRIME_BYTES.saturating_sub(shared.len())];
        padded.extend_from_slice(&shared);
        let mut key = [0_u8; KEY_BYTES];
        Hkdf::<Sha256>::new(None, &padded)
            .expand(&[], &mut key)
            .expect("16 bytes is a valid HKDF-SHA256 length");
        self.transport_key = Some(key);
        Ok(())
    }

    pub(super) fn send(&self, secret: Option<&str>) -> Result<String, ExchangeError> {
        let public_only = self.begin();
        let (Some(secret), Some(key)) = (secret, self.transport_key) else {
            return Ok(public_only);
        };
        let iv = random_bytes::<IV_BYTES>()?;
        let encrypted = Encryptor::<Aes128>::new(&key.into(), &iv.into())
            .encrypt_padded_vec::<Pkcs7>(secret.as_bytes());
        Ok(format!(
            "{public_only}secret={}\niv={}\n",
            base64::encode(&encrypted),
            base64::encode(&iv)
        ))
    }
}

fn peer_public(exchange: &str) -> Result<Vec<u8>, ExchangeError> {
    let mut lines = exchange.lines().map(str::trim);
    if !lines.any(|line| line == SECTION) {
        return Err(ExchangeError::NotOurProtocol);
    }
    lines
        .take_while(|line| !line.starts_with('['))
        .find_map(|line| line.strip_prefix("public="))
        .and_then(base64::decode)
        .ok_or(ExchangeError::NoPublicKey)
}

fn random_bytes<const N: usize>() -> Result<[u8; N], ExchangeError> {
    let mut bytes = [0_u8; N];
    let mut filled = 0;
    while filled < N {
        filled +=
            rustix::rand::getrandom(&mut bytes[filled..], rustix::rand::GetRandomFlags::empty())
                .map_err(ExchangeError::NoRandomness)?;
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cbc::Decryptor;
    use cbc::cipher::BlockModeDecrypt;

    fn field(exchange: &str, name: &str) -> Vec<u8> {
        let prefix = format!("{name}=");
        let value = exchange
            .lines()
            .find_map(|line| line.strip_prefix(prefix.as_str()))
            .unwrap();
        base64::decode(value).unwrap()
    }

    #[test]
    fn the_other_side_decrypts_what_we_send() {
        let mut ours = SecretExchange::new().unwrap();
        let mut theirs = SecretExchange::new().unwrap();
        theirs.receive(&ours.begin()).unwrap();
        ours.receive(&theirs.begin()).unwrap();
        let sent = ours.send(Some("correct horse")).unwrap();
        let key = theirs.transport_key.unwrap();
        let iv: [u8; IV_BYTES] = field(&sent, "iv").try_into().unwrap();
        let plain = Decryptor::<Aes128>::new(&key.into(), &iv.into())
            .decrypt_padded_vec::<Pkcs7>(&field(&sent, "secret"))
            .unwrap();
        assert_eq!(plain, b"correct horse");
    }

    #[test]
    fn a_reply_without_a_secret_carries_only_the_public_key() {
        let mut ours = SecretExchange::new().unwrap();
        let theirs = SecretExchange::new().unwrap();
        ours.receive(&theirs.begin()).unwrap();
        let sent = ours.send(None).unwrap();
        assert!(sent.starts_with("[sx-aes-1]\npublic="));
        assert!(!sent.contains("secret="));
    }

    #[test]
    fn another_protocol_or_a_trivial_key_is_refused() {
        let mut ours = SecretExchange::new().unwrap();
        assert!(matches!(
            ours.receive("[sx-other]\npublic=AQ==\n"),
            Err(ExchangeError::NotOurProtocol)
        ));
        assert!(matches!(
            ours.receive("[sx-aes-1]\npublic=AQ==\n"),
            Err(ExchangeError::NoPublicKey)
        ));
    }
}
