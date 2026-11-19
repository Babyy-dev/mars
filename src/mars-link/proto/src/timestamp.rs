use std::time::SystemTime;
use std::time::UNIX_EPOCH;

pub(crate) const TIMESTAMP_LEN: usize = 12;
const TAI64_EPOCH: u64 = 1 << 62;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Timestamp([u8; TIMESTAMP_LEN]);

impl Timestamp {
    #[must_use]
    pub fn at(time: SystemTime) -> Self {
        let since_epoch = time.duration_since(UNIX_EPOCH).unwrap_or_default();
        let mut bytes = [0; TIMESTAMP_LEN];
        bytes[..8].copy_from_slice(&(TAI64_EPOCH + since_epoch.as_secs()).to_be_bytes());
        bytes[8..].copy_from_slice(&since_epoch.subsec_nanos().to_be_bytes());
        Self(bytes)
    }

    #[must_use]
    pub fn from_bytes(bytes: [u8; TIMESTAMP_LEN]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub fn as_bytes(&self) -> &[u8; TIMESTAMP_LEN] {
        &self.0
    }
}
