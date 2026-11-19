use std::fs;
use std::io;
use std::io::Write;
use std::net::IpAddr;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::path::PathBuf;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use mars_link_proto::Identity;
use mars_link_proto::PairSecret;
use mars_link_proto::PublicKey;
use mars_link_proto::Timestamp;
use serde::Deserialize;
use serde::Serialize;

const IDENTITY_FILE: &str = "identity";
const PAIRS_FILE: &str = "pairs.json";
const PRIVATE_DIR: u32 = 0o700;
const PRIVATE_FILE: u32 = 0o600;

#[derive(Debug, thiserror::Error)]
pub(crate) enum StoreError {
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("{}: {reason}", path.display())]
    Corrupt { path: PathBuf, reason: String },
}

pub(crate) struct Pair {
    pub(crate) key: PublicKey,
    pub(crate) name: String,
    pub(crate) secret: PairSecret,
    pub(crate) last_accepted: Option<Timestamp>,
    pub(crate) last_address: Option<IpAddr>,
}

#[derive(Serialize, Deserialize)]
struct StoredPair {
    key: String,
    name: String,
    secret: String,
    last_accepted: Option<String>,
    last_address: Option<IpAddr>,
}

pub(crate) struct Store {
    dir: PathBuf,
}

impl Store {
    pub(crate) fn open(dir: PathBuf) -> Result<Self, StoreError> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(PRIVATE_DIR)
            .create(&dir)
            .map_err(|source| StoreError::Io {
                path: dir.clone(),
                source,
            })?;
        Ok(Self { dir })
    }

    pub(crate) fn identity(&self) -> Result<Identity, StoreError> {
        let path = self.dir.join(IDENTITY_FILE);
        match fs::read(&path) {
            Ok(bytes) => {
                let private = bytes.try_into().map_err(|_| StoreError::Corrupt {
                    path: path.clone(),
                    reason: "not a 32-byte key".to_owned(),
                })?;
                Ok(Identity::from_private(private))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let identity = Identity::generate();
                write_private(&path, identity.private_bytes())?;
                Ok(identity)
            }
            Err(source) => Err(StoreError::Io { path, source }),
        }
    }

    pub(crate) fn pairs(&self) -> Result<Vec<Pair>, StoreError> {
        let path = self.dir.join(PAIRS_FILE);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(source) => return Err(StoreError::Io { path, source }),
        };
        let stored: Vec<StoredPair> =
            serde_json::from_str(&text).map_err(|error| corrupt(&path, &error))?;
        stored
            .into_iter()
            .map(|pair| pair.into_pair().map_err(|reason| corrupt(&path, &reason)))
            .collect()
    }

    pub(crate) fn save_pairs(&self, pairs: &[Pair]) -> Result<(), StoreError> {
        let stored: Vec<StoredPair> = pairs.iter().map(StoredPair::from_pair).collect();
        let text = serde_json::to_string_pretty(&stored).expect("pairs always serialise");
        let path = self.dir.join(PAIRS_FILE);
        let staging = self.dir.join(format!("{PAIRS_FILE}.new"));
        write_private(&staging, text.as_bytes())?;
        fs::rename(&staging, &path).map_err(|source| StoreError::Io { path, source })
    }
}

impl StoredPair {
    fn from_pair(pair: &Pair) -> Self {
        Self {
            key: pair.key.to_string(),
            name: pair.name.clone(),
            secret: URL_SAFE_NO_PAD.encode(pair.secret.as_bytes()),
            last_accepted: pair
                .last_accepted
                .map(|stamp| URL_SAFE_NO_PAD.encode(stamp.as_bytes())),
            last_address: pair.last_address,
        }
    }

    fn into_pair(self) -> Result<Pair, String> {
        let key = self.key.parse().map_err(|error| format!("key: {error}"))?;
        let secret = decode_array(&self.secret).ok_or("secret: not a 32-byte value")?;
        let last_accepted = match self.last_accepted {
            Some(text) => Some(decode_array(&text).ok_or("last_accepted: not a timestamp")?),
            None => None,
        };
        Ok(Pair {
            key,
            name: self.name,
            secret: PairSecret::from_bytes(secret),
            last_accepted: last_accepted.map(Timestamp::from_bytes),
            last_address: self.last_address,
        })
    }
}

fn decode_array<const N: usize>(text: &str) -> Option<[u8; N]> {
    URL_SAFE_NO_PAD.decode(text).ok()?.try_into().ok()
}

fn corrupt(path: &Path, reason: &dyn ToString) -> StoreError {
    StoreError::Corrupt {
        path: path.to_owned(),
        reason: reason.to_string(),
    }
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(PRIVATE_FILE)
        .open(path)
        .and_then(|mut file| file.write_all(bytes))
        .map_err(|source| StoreError::Io {
            path: path.to_owned(),
            source,
        })
}
