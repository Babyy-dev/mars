pub const CAMERA_MESSAGE: u8 = 4;
pub const HEADER_LEN: usize = 16;
const KEYFRAME_FLAG: u8 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CameraFrame {
    pub keyframe: bool,
    pub rotation: u16,
    pub frame: u32,
    pub captured_us: u64,
}

impl CameraFrame {
    #[must_use]
    pub fn message(&self, access_unit: &[u8]) -> Vec<u8> {
        let mut message = Vec::with_capacity(HEADER_LEN + access_unit.len());
        message.push(CAMERA_MESSAGE);
        message.push(if self.keyframe { KEYFRAME_FLAG } else { 0 });
        message.extend_from_slice(&self.rotation.to_be_bytes());
        message.extend_from_slice(&self.frame.to_be_bytes());
        message.extend_from_slice(&self.captured_us.to_be_bytes());
        message.extend_from_slice(access_unit);
        message
    }

    #[must_use]
    pub fn read(message: &[u8]) -> Option<(CameraFrame, &[u8])> {
        let (header, access_unit) = message.split_at_checked(HEADER_LEN)?;
        if header[0] != CAMERA_MESSAGE {
            return None;
        }
        let read = CameraFrame {
            keyframe: header[1] & KEYFRAME_FLAG != 0,
            rotation: u16::from_be_bytes(header[2..4].try_into().expect("2 bytes")),
            frame: u32::from_be_bytes(header[4..8].try_into().expect("4 bytes")),
            captured_us: u64::from_be_bytes(header[8..16].try_into().expect("8 bytes")),
        };
        Some((read, access_unit))
    }
}

#[must_use]
pub fn is_camera(message: &[u8]) -> bool {
    message.first() == Some(&CAMERA_MESSAGE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_reads_back_as_written() {
        let frame = CameraFrame {
            keyframe: true,
            rotation: 270,
            frame: 0x0102_0304,
            captured_us: 0x0011_2233_4455_6677,
        };
        let message = frame.message(&[0, 0, 0, 1, 0x65]);
        assert_eq!(
            &message[..HEADER_LEN],
            &[
                4, 1, 0x01, 0x0e, 1, 2, 3, 4, 0, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77
            ]
        );
        assert_eq!(
            CameraFrame::read(&message),
            Some((frame, &[0, 0, 0, 1, 0x65][..]))
        );
        assert!(is_camera(&message));
    }

    #[test]
    fn other_messages_are_not_camera_frames() {
        assert!(!is_camera(b"{}"));
        assert!(!is_camera(&[]));
        assert_eq!(CameraFrame::read(&[4, 0, 0]), None);
        assert_eq!(CameraFrame::read(&[3; HEADER_LEN]), None);
    }
}
