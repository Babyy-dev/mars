pub const FRAME_MESSAGE: u8 = 2;
pub const HEADER_LEN: usize = 22;
const KEYFRAME_FLAG: u8 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameHeader {
    pub keyframe: bool,
    pub stream: u32,
    pub frame: u32,
    pub width: u16,
    pub height: u16,
    pub captured_us: u64,
}

impl FrameHeader {
    #[must_use]
    pub fn message(&self, access_unit: &[u8]) -> Vec<u8> {
        let mut message = Vec::with_capacity(HEADER_LEN + access_unit.len());
        message.push(FRAME_MESSAGE);
        message.push(if self.keyframe { KEYFRAME_FLAG } else { 0 });
        message.extend_from_slice(&self.stream.to_be_bytes());
        message.extend_from_slice(&self.frame.to_be_bytes());
        message.extend_from_slice(&self.width.to_be_bytes());
        message.extend_from_slice(&self.height.to_be_bytes());
        message.extend_from_slice(&self.captured_us.to_be_bytes());
        message.extend_from_slice(access_unit);
        message
    }

    #[must_use]
    pub fn read(message: &[u8]) -> Option<(FrameHeader, &[u8])> {
        let (header, access_unit) = message.split_at_checked(HEADER_LEN)?;
        if header[0] != FRAME_MESSAGE {
            return None;
        }
        let word = |at: usize| u32::from_be_bytes(header[at..at + 4].try_into().expect("4 bytes"));
        let half = |at: usize| u16::from_be_bytes(header[at..at + 2].try_into().expect("2 bytes"));
        let captured_us = u64::from_be_bytes(header[14..22].try_into().expect("8 bytes"));
        let read = FrameHeader {
            keyframe: header[1] & KEYFRAME_FLAG != 0,
            stream: word(2),
            frame: word(6),
            width: half(10),
            height: half(12),
            captured_us,
        };
        Some((read, access_unit))
    }
}

#[must_use]
pub fn is_frame(message: &[u8]) -> bool {
    message.first() == Some(&FRAME_MESSAGE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_reads_back_as_written() {
        let header = FrameHeader {
            keyframe: true,
            stream: 7,
            frame: 0x0102_0304,
            width: 2800,
            height: 1752,
            captured_us: 0x0011_2233_4455_6677,
        };
        let message = header.message(&[0, 0, 0, 1, 0x67]);
        assert_eq!(message.len(), HEADER_LEN + 5);
        assert_eq!(
            &message[..HEADER_LEN],
            &[
                2, 1, 0, 0, 0, 7, 1, 2, 3, 4, 0x0a, 0xf0, 0x06, 0xd8, 0, 0x11, 0x22, 0x33, 0x44,
                0x55, 0x66, 0x77
            ]
        );
        assert_eq!(
            FrameHeader::read(&message),
            Some((header, &[0, 0, 0, 1, 0x67][..]))
        );
        assert!(is_frame(&message));
    }

    #[test]
    fn other_messages_are_not_frames() {
        assert!(!is_frame(b"{\"type\":\"x\"}"));
        assert!(!is_frame(&[]));
        assert_eq!(FrameHeader::read(&[2, 0, 0]), None);
        let mut chunk = vec![0; HEADER_LEN];
        chunk[0] = 0;
        assert_eq!(FrameHeader::read(&chunk), None);
    }
}
