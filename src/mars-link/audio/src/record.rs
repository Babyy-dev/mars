pub const AUDIO_MESSAGE: u8 = 3;
pub const SPEAKER_HEADER_LEN: usize = 18;
pub const MICROPHONE_HEADER_LEN: usize = 10;
const PING_LEN: usize = 10;
const PONG_LEN: usize = 18;
const SPEAKER: u8 = 0;
const MICROPHONE: u8 = 1;
const PING: u8 = 2;
const PONG: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioRecord<'a> {
    Speaker {
        stream: u32,
        sequence: u32,
        play_at_ns: u64,
        opus: &'a [u8],
    },
    Microphone {
        stream: u32,
        sequence: u32,
        opus: &'a [u8],
    },
    ClockPing {
        laptop_ns: u64,
    },
    ClockPong {
        laptop_ns: u64,
        device_ns: u64,
    },
}

impl AudioRecord<'_> {
    #[must_use]
    pub fn message(&self) -> Vec<u8> {
        let mut message = Vec::with_capacity(SPEAKER_HEADER_LEN + self.payload().len());
        message.push(AUDIO_MESSAGE);
        match *self {
            AudioRecord::Speaker {
                stream,
                sequence,
                play_at_ns,
                opus,
            } => {
                message.push(SPEAKER);
                message.extend_from_slice(&stream.to_be_bytes());
                message.extend_from_slice(&sequence.to_be_bytes());
                message.extend_from_slice(&play_at_ns.to_be_bytes());
                message.extend_from_slice(opus);
            }
            AudioRecord::Microphone {
                stream,
                sequence,
                opus,
            } => {
                message.push(MICROPHONE);
                message.extend_from_slice(&stream.to_be_bytes());
                message.extend_from_slice(&sequence.to_be_bytes());
                message.extend_from_slice(opus);
            }
            AudioRecord::ClockPing { laptop_ns } => {
                message.push(PING);
                message.extend_from_slice(&laptop_ns.to_be_bytes());
            }
            AudioRecord::ClockPong {
                laptop_ns,
                device_ns,
            } => {
                message.push(PONG);
                message.extend_from_slice(&laptop_ns.to_be_bytes());
                message.extend_from_slice(&device_ns.to_be_bytes());
            }
        }
        message
    }

    fn payload(&self) -> &[u8] {
        match self {
            AudioRecord::Speaker { opus, .. } | AudioRecord::Microphone { opus, .. } => opus,
            AudioRecord::ClockPing { .. } | AudioRecord::ClockPong { .. } => &[],
        }
    }

    #[must_use]
    pub fn read(message: &[u8]) -> Option<AudioRecord<'_>> {
        let (&first, rest) = message.split_first()?;
        if first != AUDIO_MESSAGE {
            return None;
        }
        let (&kind, _) = rest.split_first()?;
        let word = |at: usize| {
            Some(u32::from_be_bytes(
                message.get(at..at + 4)?.try_into().ok()?,
            ))
        };
        let long = |at: usize| {
            Some(u64::from_be_bytes(
                message.get(at..at + 8)?.try_into().ok()?,
            ))
        };
        match kind {
            SPEAKER => Some(AudioRecord::Speaker {
                stream: word(2)?,
                sequence: word(6)?,
                play_at_ns: long(10)?,
                opus: message.get(SPEAKER_HEADER_LEN..)?,
            }),
            MICROPHONE => Some(AudioRecord::Microphone {
                stream: word(2)?,
                sequence: word(6)?,
                opus: message.get(MICROPHONE_HEADER_LEN..)?,
            }),
            PING if message.len() == PING_LEN => Some(AudioRecord::ClockPing {
                laptop_ns: long(2)?,
            }),
            PONG if message.len() == PONG_LEN => Some(AudioRecord::ClockPong {
                laptop_ns: long(2)?,
                device_ns: long(10)?,
            }),
            _ => None,
        }
    }
}

#[must_use]
pub fn is_audio(message: &[u8]) -> bool {
    message.first() == Some(&AUDIO_MESSAGE)
}

#[must_use]
pub fn pong_for(message: &[u8], device_ns: u64) -> Option<Vec<u8>> {
    match AudioRecord::read(message)? {
        AudioRecord::ClockPing { laptop_ns } => Some(
            AudioRecord::ClockPong {
                laptop_ns,
                device_ns,
            }
            .message(),
        ),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_speaker_frame_reads_back_as_written() {
        let frame = AudioRecord::Speaker {
            stream: 7,
            sequence: 0x0102_0304,
            play_at_ns: 0x0011_2233_4455_6677,
            opus: &[0xfc, 0xff, 0xfe],
        };
        let message = frame.message();
        assert_eq!(
            message,
            [
                3, 0, 0, 0, 0, 7, 1, 2, 3, 4, 0, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0xfc,
                0xff, 0xfe
            ]
        );
        assert_eq!(AudioRecord::read(&message), Some(frame));
        assert!(is_audio(&message));
    }

    #[test]
    fn a_microphone_frame_reads_back_as_written() {
        let frame = AudioRecord::Microphone {
            stream: 2,
            sequence: 9,
            opus: &[0x78, 1],
        };
        let message = frame.message();
        assert_eq!(message, [3, 1, 0, 0, 0, 2, 0, 0, 0, 9, 0x78, 1]);
        assert_eq!(AudioRecord::read(&message), Some(frame));
    }

    #[test]
    fn a_ping_is_answered_with_both_times() {
        let ping = AudioRecord::ClockPing { laptop_ns: 5 }.message();
        assert_eq!(ping, [3, 2, 0, 0, 0, 0, 0, 0, 0, 5]);
        let pong = pong_for(&ping, 9).unwrap();
        assert_eq!(
            AudioRecord::read(&pong),
            Some(AudioRecord::ClockPong {
                laptop_ns: 5,
                device_ns: 9
            })
        );
        assert_eq!(pong_for(&pong, 9), None);
    }

    #[test]
    fn short_or_foreign_messages_are_not_audio() {
        assert_eq!(AudioRecord::read(&[3, 0, 0, 0]), None);
        assert_eq!(AudioRecord::read(&[3, 2, 0]), None);
        assert_eq!(AudioRecord::read(&[3, 9, 0, 0, 0, 0, 0, 0, 0, 0]), None);
        assert_eq!(AudioRecord::read(&[2, 0]), None);
        assert!(!is_audio(b"{\"type\":\"x\"}"));
        assert!(!is_audio(&[]));
    }
}
