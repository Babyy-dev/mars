pub const SOCKET_DIR: &str = "mars-camera";
pub const SOCKET_NAME: &str = "feed";
pub const LARGEST_MESSAGE: usize = 16 << 20;

const OFFER: u8 = 1;
const GONE: u8 = 2;
const USE: u8 = 3;
const FRAME: u8 = 4;
const WANT: u8 = 5;
const KEYFRAME: u8 = 6;
const STATE: u8 = 7;
const FRAME_HEADER_LEN: usize = 11;
const KEYFRAME_FLAG: u8 = 1;
const LENGTH_LEN: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToMonitor {
    Offer {
        key: String,
        name: String,
        lenses: Vec<String>,
    },
    Gone {
        key: String,
    },
    Use {
        key: String,
    },
    Frame {
        keyframe: bool,
        rotation: u16,
        captured_us: u64,
        access_unit: Vec<u8>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FromMonitor {
    Want { on: bool, key: String },
    Keyframe { key: String },
    State { source: String, showing: String },
}

fn framed(kind: u8, parts: &[&[u8]]) -> Vec<u8> {
    let payload: usize = parts.iter().map(|part| part.len()).sum();
    let length = u32::try_from(payload + 1).unwrap_or(u32::MAX);
    let mut message = Vec::with_capacity(LENGTH_LEN + 1 + payload);
    message.extend_from_slice(&length.to_le_bytes());
    message.push(kind);
    for part in parts {
        message.extend_from_slice(part);
    }
    message
}

fn plain(text: &str) -> String {
    text.chars()
        .map(|letter| if letter.is_control() { ' ' } else { letter })
        .collect()
}

#[must_use]
pub fn frame_message(
    keyframe: bool,
    rotation: u16,
    captured_us: u64,
    access_unit: &[u8],
) -> Vec<u8> {
    let mut header = [0; FRAME_HEADER_LEN];
    header[0] = if keyframe { KEYFRAME_FLAG } else { 0 };
    header[1..3].copy_from_slice(&rotation.to_le_bytes());
    header[3..11].copy_from_slice(&captured_us.to_le_bytes());
    framed(FRAME, &[&header, access_unit])
}

impl ToMonitor {
    #[must_use]
    pub fn message(&self) -> Vec<u8> {
        match self {
            ToMonitor::Offer { key, name, lenses } => {
                let text = format!("{key}\t{}\t{}", plain(name), lenses.join(","));
                framed(OFFER, &[text.as_bytes()])
            }
            ToMonitor::Gone { key } => framed(GONE, &[key.as_bytes()]),
            ToMonitor::Use { key } => framed(USE, &[key.as_bytes()]),
            ToMonitor::Frame {
                keyframe,
                rotation,
                captured_us,
                access_unit,
            } => frame_message(*keyframe, *rotation, *captured_us, access_unit),
        }
    }

    #[must_use]
    pub fn read(kind: u8, payload: &[u8]) -> Option<Self> {
        if kind == FRAME {
            let (header, access_unit) = payload.split_at_checked(FRAME_HEADER_LEN)?;
            return Some(ToMonitor::Frame {
                keyframe: header[0] & KEYFRAME_FLAG != 0,
                rotation: u16::from_le_bytes(header[1..3].try_into().expect("2 bytes")),
                captured_us: u64::from_le_bytes(header[3..11].try_into().expect("8 bytes")),
                access_unit: access_unit.to_vec(),
            });
        }
        let text = std::str::from_utf8(payload).ok()?.to_owned();
        match kind {
            OFFER => {
                let mut fields = text.splitn(3, '\t');
                let key = fields.next()?.to_owned();
                let name = fields.next()?.to_owned();
                let lenses = fields
                    .next()?
                    .split(',')
                    .filter(|lens| !lens.is_empty())
                    .map(str::to_owned)
                    .collect();
                Some(ToMonitor::Offer { key, name, lenses })
            }
            GONE => Some(ToMonitor::Gone { key: text }),
            USE => Some(ToMonitor::Use { key: text }),
            _ => None,
        }
    }
}

impl FromMonitor {
    #[must_use]
    pub fn message(&self) -> Vec<u8> {
        match self {
            FromMonitor::Want { on, key } => framed(WANT, &[&[u8::from(*on)], key.as_bytes()]),
            FromMonitor::Keyframe { key } => framed(KEYFRAME, &[key.as_bytes()]),
            FromMonitor::State { source, showing } => {
                framed(STATE, &[format!("{source}\t{showing}").as_bytes()])
            }
        }
    }

    #[must_use]
    pub fn read(kind: u8, payload: &[u8]) -> Option<Self> {
        match kind {
            WANT => {
                let (on, key) = payload.split_first()?;
                let key = std::str::from_utf8(key).ok()?.to_owned();
                Some(FromMonitor::Want { on: *on != 0, key })
            }
            KEYFRAME => Some(FromMonitor::Keyframe {
                key: std::str::from_utf8(payload).ok()?.to_owned(),
            }),
            STATE => {
                let text = std::str::from_utf8(payload).ok()?;
                let (source, showing) = text.split_once('\t').unwrap_or((text, ""));
                Some(FromMonitor::State {
                    source: source.to_owned(),
                    showing: showing.to_owned(),
                })
            }
            _ => None,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct TooLarge;

#[derive(Default)]
pub struct FeedReader {
    buffer: Vec<u8>,
}

impl FeedReader {
    pub fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
    }

    pub fn next_message(&mut self) -> Result<Option<(u8, Vec<u8>)>, TooLarge> {
        let Some(length) = self.buffer.first_chunk::<LENGTH_LEN>() else {
            return Ok(None);
        };
        let length = usize::try_from(u32::from_le_bytes(*length)).map_err(|_| TooLarge)?;
        if length == 0 || length > LARGEST_MESSAGE {
            return Err(TooLarge);
        }
        if self.buffer.len() < LENGTH_LEN + length {
            return Ok(None);
        }
        let message: Vec<u8> = self.buffer.drain(..LENGTH_LEN + length).collect();
        Ok(Some((
            message[LENGTH_LEN],
            message[LENGTH_LEN + 1..].to_vec(),
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn through_reader(message: &[u8]) -> (u8, Vec<u8>) {
        let mut reader = FeedReader::default();
        let (first, rest) = message.split_at(3);
        reader.push(first);
        assert_eq!(reader.next_message(), Ok(None));
        reader.push(rest);
        let read = reader.next_message().unwrap().unwrap();
        assert_eq!(reader.next_message(), Ok(None));
        read
    }

    #[test]
    fn an_offer_is_one_length_prefixed_line() {
        let offer = ToMonitor::Offer {
            key: "KEY".to_owned(),
            name: "Tab\tS10".to_owned(),
            lenses: vec!["back".to_owned(), "front".to_owned()],
        };
        let message = offer.message();
        assert_eq!(&message[..5], &[23, 0, 0, 0, 1]);
        assert_eq!(&message[5..], b"KEY\tTab S10\tback,front");
        let (kind, payload) = through_reader(&message);
        assert_eq!(
            ToMonitor::read(kind, &payload),
            Some(ToMonitor::Offer {
                key: "KEY".to_owned(),
                name: "Tab S10".to_owned(),
                lenses: vec!["back".to_owned(), "front".to_owned()],
            })
        );
    }

    #[test]
    fn a_frame_carries_its_header_little_endian() {
        let message = frame_message(true, 90, 0x0102_0304_0506_0708, &[0, 0, 0, 1, 0x65]);
        assert_eq!(
            message,
            [
                &[17, 0, 0, 0, 4, 1, 90, 0, 8, 7, 6, 5, 4, 3, 2, 1][..],
                &[0, 0, 0, 1, 0x65]
            ]
            .concat()
        );
        let (kind, payload) = through_reader(&message);
        assert_eq!(
            ToMonitor::read(kind, &payload),
            Some(ToMonitor::Frame {
                keyframe: true,
                rotation: 90,
                captured_us: 0x0102_0304_0506_0708,
                access_unit: vec![0, 0, 0, 1, 0x65],
            })
        );
    }

    #[test]
    fn the_monitor_messages_read_back() {
        for told in [
            FromMonitor::Want {
                on: true,
                key: "KEY".to_owned(),
            },
            FromMonitor::Want {
                on: false,
                key: "KEY".to_owned(),
            },
            FromMonitor::Keyframe {
                key: "KEY".to_owned(),
            },
            FromMonitor::State {
                source: "KEY".to_owned(),
                showing: String::new(),
            },
        ] {
            let (kind, payload) = through_reader(&told.message());
            assert_eq!(FromMonitor::read(kind, &payload), Some(told));
        }
        assert_eq!(FromMonitor::read(9, b"x"), None);
        assert_eq!(FromMonitor::read(5, b""), None);
    }

    #[test]
    fn a_length_out_of_bounds_is_refused() {
        let mut reader = FeedReader::default();
        reader.push(&[0, 0, 0, 0]);
        assert_eq!(reader.next_message(), Err(TooLarge));
        let mut reader = FeedReader::default();
        reader.push(&u32::MAX.to_le_bytes());
        assert_eq!(reader.next_message(), Err(TooLarge));
    }
}
