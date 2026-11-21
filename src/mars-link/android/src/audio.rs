use std::collections::HashMap;
use std::sync::Mutex;

use mars_link_audio::record;
use mars_link_core::Lane;
use mars_link_core::NodeHandle;
use mars_link_proto::PublicKey;
use rustix::time::ClockId;
use tokio::sync::mpsc;

pub(crate) const SPEAKER_QUEUE: usize = 32;
const NANOS_PER_SECOND: u64 = 1_000_000_000;

#[derive(Default)]
pub(crate) struct Lanes(Mutex<HashMap<PublicKey, Lane>>);

impl Lanes {
    pub(crate) fn cached(&self, peer: PublicKey) -> Option<Lane> {
        let mut lanes = self.0.lock().ok()?;
        match lanes.get(&peer) {
            Some(lane) if !lane.is_closed() => Some(lane.clone()),
            Some(_) => {
                lanes.remove(&peer);
                None
            }
            None => None,
        }
    }

    pub(crate) fn remember(&self, peer: PublicKey, lane: Lane) {
        if let Ok(mut lanes) = self.0.lock() {
            lanes.insert(peer, lane);
        }
    }

    pub(crate) async fn get(&self, node: &NodeHandle, peer: PublicKey) -> Option<Lane> {
        if let Some(lane) = self.cached(peer) {
            return Some(lane);
        }
        let lane = node.live_lane(peer).await.ok().flatten()?;
        self.remember(peer, lane.clone());
        Some(lane)
    }
}

pub(crate) fn monotonic_ns() -> u64 {
    let now = rustix::time::clock_gettime(ClockId::Monotonic);
    let seconds = u64::try_from(now.tv_sec).unwrap_or_default();
    let nanos = u64::try_from(now.tv_nsec).unwrap_or_default();
    seconds * NANOS_PER_SECOND + nanos
}

pub(crate) async fn route(
    node: &NodeHandle,
    lanes: &Lanes,
    speaker: &mpsc::Sender<Vec<u8>>,
    peer: PublicKey,
    message: Vec<u8>,
) {
    match record::AudioRecord::read(&message) {
        Some(record::AudioRecord::ClockPing { .. }) => {
            let arrived = monotonic_ns();
            let Some(pong) = record::pong_for(&message, arrived) else {
                return;
            };
            let Some(lane) = lanes.get(node, peer).await else {
                return;
            };
            if lane.try_send(pong).is_err() {
                log::debug!("a clock pong was dropped: the live lane is busy");
            }
        }
        Some(record::AudioRecord::Speaker { .. }) => {
            let queued = speaker.try_send(message).is_ok();
            if !queued {
                log::debug!("a speaker record was dropped: nothing reads them");
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_monotonic_clock_never_goes_back() {
        let first = monotonic_ns();
        assert!(first > 0);
        assert!(monotonic_ns() >= first);
    }
}
