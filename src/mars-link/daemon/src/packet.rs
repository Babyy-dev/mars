use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;

pub(crate) const PING: &str = "kdeconnect.ping";

#[derive(Serialize, Deserialize)]
pub(crate) struct Packet {
    pub(crate) id: u64,
    #[serde(rename = "type")]
    pub(crate) kind: String,
    pub(crate) body: Value,
}

impl Packet {
    pub(crate) fn new(kind: &str, body: Value) -> Self {
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        Self {
            id: u64::try_from(millis).unwrap_or(u64::MAX),
            kind: kind.to_owned(),
            body,
        }
    }

    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("a packet always serialises")
    }
}
