use std::time::Duration;

const SOUNDING: u8 = b'A';
const QUIET: u8 = b'Q';
const PACKET: u8 = b'P';
const LATENCY: u8 = b'L';
const TARGET: u8 = b'T';
const RECORDING: u8 = b'R';
const IDLE: u8 = b'I';
const READY: u8 = b'O';
const TIME_LEN: usize = 8;
const PACKET_HEADER_LEN: usize = 9;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    Ready,
    Sounding,
    Quiet,
    Packet { heard_at_ns: i64, opus: Vec<u8> },
    Recording,
    Idle,
}

impl Heard {
    #[must_use]
    pub fn read(message: &[u8]) -> Option<Self> {
        let (&kind, rest) = message.split_first()?;
        match (kind, rest.len()) {
            (READY, 0) => Some(Self::Ready),
            (SOUNDING, 0) => Some(Self::Sounding),
            (QUIET, 0) => Some(Self::Quiet),
            (RECORDING, 0) => Some(Self::Recording),
            (IDLE, 0) => Some(Self::Idle),
            (PACKET, length) if length > TIME_LEN => {
                let (time, opus) = rest.split_at(TIME_LEN);
                Some(Self::Packet {
                    heard_at_ns: i64::from_le_bytes(time.try_into().ok()?),
                    opus: opus.to_vec(),
                })
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Told<'a> {
    Latency(Duration),
    Target(Duration),
    Packet {
        stream: u32,
        sequence: u32,
        opus: &'a [u8],
    },
}

impl Told<'_> {
    #[must_use]
    pub fn message(&self) -> Vec<u8> {
        match *self {
            Told::Latency(latency) => timed(LATENCY, latency),
            Told::Target(target) => timed(TARGET, target),
            Told::Packet {
                stream,
                sequence,
                opus,
            } => {
                let mut message = Vec::with_capacity(PACKET_HEADER_LEN + opus.len());
                message.push(PACKET);
                message.extend_from_slice(&stream.to_le_bytes());
                message.extend_from_slice(&sequence.to_le_bytes());
                message.extend_from_slice(opus);
                message
            }
        }
    }
}

fn timed(kind: u8, time: Duration) -> Vec<u8> {
    let nanos = i64::try_from(time.as_nanos()).unwrap_or(i64::MAX);
    let mut message = Vec::with_capacity(1 + TIME_LEN);
    message.push(kind);
    message.extend_from_slice(&nanos.to_le_bytes());
    message
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_and_packets_from_the_node_are_read() {
        assert_eq!(Heard::read(b"O"), Some(Heard::Ready));
        assert_eq!(Heard::read(b"A"), Some(Heard::Sounding));
        assert_eq!(Heard::read(b"Q"), Some(Heard::Quiet));
        assert_eq!(Heard::read(b"R"), Some(Heard::Recording));
        assert_eq!(Heard::read(b"I"), Some(Heard::Idle));
        let mut packet = vec![b'P'];
        packet.extend_from_slice(&(-5_i64).to_le_bytes());
        packet.extend_from_slice(&[0xfc, 1]);
        assert_eq!(
            Heard::read(&packet),
            Some(Heard::Packet {
                heard_at_ns: -5,
                opus: vec![0xfc, 1]
            })
        );
    }

    #[test]
    fn broken_messages_from_the_node_are_ignored() {
        assert_eq!(Heard::read(b""), None);
        assert_eq!(Heard::read(b"AA"), None);
        assert_eq!(Heard::read(b"P1234567"), None);
        assert_eq!(Heard::read(b"P12345678"), None);
        assert_eq!(Heard::read(b"Z"), None);
    }

    #[test]
    fn what_the_node_is_told_is_little_endian() {
        assert_eq!(
            Told::Latency(Duration::from_millis(100)).message(),
            [b'L', 0x00, 0xe1, 0xf5, 0x05, 0, 0, 0, 0]
        );
        assert_eq!(Told::Target(Duration::from_nanos(1)).message()[0], b'T');
        assert_eq!(
            Told::Packet {
                stream: 1,
                sequence: 2,
                opus: &[9]
            }
            .message(),
            [b'P', 1, 0, 0, 0, 2, 0, 0, 0, 9]
        );
    }
}
