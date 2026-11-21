use std::collections::VecDeque;
use std::time::Duration;

use crate::record::AudioRecord;

pub const NETWORK_BUDGET: Duration = Duration::from_millis(60);
pub const CABLE_BUDGET: Duration = Duration::from_millis(25);
pub const UNKNOWN_OUTPUT_LATENCY: Duration = Duration::from_millis(40);
pub const LATENCY_STEP: Duration = Duration::from_millis(5);
const WAITING_PACKETS: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Network,
    Cable,
}

#[must_use]
pub fn latency(transport: Transport, device_output: Option<Duration>) -> Duration {
    let budget = match transport {
        Transport::Network => NETWORK_BUDGET,
        Transport::Cable => CABLE_BUDGET,
    };
    budget + device_output.unwrap_or(UNKNOWN_OUTPUT_LATENCY)
}

#[must_use]
pub fn worth_changing(current: Duration, wanted: Duration) -> bool {
    current.abs_diff(wanted) >= LATENCY_STEP
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    pub offset_ns: i64,
    pub latency: Duration,
}

struct Waiting {
    sequence: u32,
    heard_at_ns: i64,
    opus: Vec<u8>,
}

pub struct SpeakerFeed {
    stream: u32,
    sequence: u32,
    waiting: VecDeque<Waiting>,
}

impl SpeakerFeed {
    #[must_use]
    pub fn new(first_stream: u32) -> Self {
        Self {
            stream: first_stream,
            sequence: 0,
            waiting: VecDeque::new(),
        }
    }

    #[must_use]
    pub fn stream(&self) -> u32 {
        self.stream
    }

    pub fn sounding(&mut self) {
        self.stream = self.stream.wrapping_add(1);
        self.sequence = 0;
        self.waiting.clear();
    }

    pub fn packet(
        &mut self,
        heard_at_ns: i64,
        opus: Vec<u8>,
        timing: Option<Timing>,
    ) -> Vec<Vec<u8>> {
        let sequence = self.sequence;
        self.sequence = self.sequence.wrapping_add(1);
        let Some(timing) = timing else {
            if self.waiting.len() == WAITING_PACKETS {
                self.waiting.pop_front();
            }
            self.waiting.push_back(Waiting {
                sequence,
                heard_at_ns,
                opus,
            });
            return Vec::new();
        };
        let waited = std::mem::take(&mut self.waiting);
        waited
            .iter()
            .filter_map(|waiting| {
                self.record(waiting.sequence, waiting.heard_at_ns, &waiting.opus, timing)
            })
            .chain(self.record(sequence, heard_at_ns, &opus, timing))
            .collect()
    }

    fn record(
        &self,
        sequence: u32,
        heard_at_ns: i64,
        opus: &[u8],
        timing: Timing,
    ) -> Option<Vec<u8>> {
        let latency_ns = i64::try_from(timing.latency.as_nanos()).ok()?;
        let play_at = heard_at_ns
            .checked_add(latency_ns)?
            .checked_add(timing.offset_ns)?;
        Some(
            AudioRecord::Speaker {
                stream: self.stream,
                sequence,
                play_at_ns: u64::try_from(play_at).ok()?,
                opus,
            }
            .message(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIMING: Timing = Timing {
        offset_ns: 1_000,
        latency: Duration::from_nanos(100),
    };

    fn read(record: &[u8]) -> (u32, u32, u64) {
        match AudioRecord::read(record) {
            Some(AudioRecord::Speaker {
                stream,
                sequence,
                play_at_ns,
                ..
            }) => (stream, sequence, play_at_ns),
            other => panic!("not a speaker record: {other:?}"),
        }
    }

    #[test]
    fn a_packet_plays_after_the_latency_on_the_device_clock() {
        let mut feed = SpeakerFeed::new(7);
        let records = feed.packet(10, vec![1], Some(TIMING));
        assert_eq!(records.len(), 1);
        assert_eq!(read(&records[0]), (7, 0, 1_110));
    }

    #[test]
    fn packets_wait_for_the_clock_and_the_oldest_are_dropped() {
        let mut feed = SpeakerFeed::new(0);
        for index in 0..12 {
            assert!(feed.packet(index, vec![0], None).is_empty());
        }
        let records = feed.packet(12, vec![0], Some(TIMING));
        let sequences: Vec<u32> = records.iter().map(|record| read(record).1).collect();
        assert_eq!(sequences, (2..=12).collect::<Vec<u32>>());
    }

    #[test]
    fn sound_after_a_quiet_spell_is_a_new_stream() {
        let mut feed = SpeakerFeed::new(u32::MAX);
        feed.packet(0, vec![0], None);
        feed.sounding();
        let records = feed.packet(5, vec![0], Some(TIMING));
        assert_eq!(records.len(), 1);
        assert_eq!(read(&records[0]).0, 0);
        assert_eq!(read(&records[0]).1, 0);
    }

    #[test]
    fn a_time_before_the_device_clock_began_is_not_sent() {
        let mut feed = SpeakerFeed::new(0);
        let early = Timing {
            offset_ns: -1_000_000,
            latency: Duration::ZERO,
        };
        assert!(feed.packet(5, vec![0], Some(early)).is_empty());
    }

    #[test]
    fn latency_is_the_transport_budget_plus_the_device_output() {
        assert_eq!(
            latency(Transport::Network, Some(Duration::from_millis(20))),
            Duration::from_millis(80)
        );
        assert_eq!(
            latency(Transport::Cable, None),
            CABLE_BUDGET + UNKNOWN_OUTPUT_LATENCY
        );
        assert!(!worth_changing(
            Duration::from_millis(80),
            Duration::from_millis(83)
        ));
        assert!(worth_changing(
            Duration::from_millis(80),
            Duration::from_millis(85)
        ));
    }
}
