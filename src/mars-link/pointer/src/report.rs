pub const MOUSE_REPORT_ID: u8 = 1;
pub const KEYBOARD_REPORT_ID: u8 = 2;
pub const MOUSE_REPORT_LENGTH: usize = 7;
pub const KEYBOARD_REPORT_LENGTH: usize = 8;
pub const KEYS_AT_ONCE: usize = 6;
pub const LARGEST_MOVE: i16 = i16::MAX;

const GENERIC_DESKTOP: [u8; 2] = [0x05, 0x01];
const USAGE_MOUSE: u8 = 0x02;
const USAGE_KEYBOARD: u8 = 0x06;
const APPLICATION_COLLECTION: [u8; 2] = [0xa1, 0x01];
const REPORT_ID_ITEM: u8 = 0x85;
const END_COLLECTION: u8 = 0xc0;

const MOUSE_BODY: &[u8] = &[
    0x09, 0x01, 0xa1, 0x00, 0x05, 0x09, 0x19, 0x01, 0x29, 0x05, 0x15, 0x00, 0x25, 0x01, 0x95, 0x05,
    0x75, 0x01, 0x81, 0x02, 0x95, 0x01, 0x75, 0x03, 0x81, 0x01, 0x05, 0x01, 0x09, 0x30, 0x09, 0x31,
    0x16, 0x01, 0x80, 0x26, 0xff, 0x7f, 0x75, 0x10, 0x95, 0x02, 0x81, 0x06, 0x09, 0x38, 0x15, 0x81,
    0x25, 0x7f, 0x75, 0x08, 0x95, 0x01, 0x81, 0x06, 0x05, 0x0c, 0x0a, 0x38, 0x02, 0x95, 0x01, 0x81,
    0x06, 0xc0,
];

const KEYBOARD_BODY: &[u8] = &[
    0x05, 0x07, 0x19, 0xe0, 0x29, 0xe7, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x08, 0x81, 0x02,
    0x95, 0x01, 0x75, 0x08, 0x81, 0x01, 0x95, 0x06, 0x75, 0x08, 0x15, 0x00, 0x25, 0x65, 0x05, 0x07,
    0x19, 0x00, 0x29, 0x65, 0x81, 0x00,
];

fn application(usage: u8, report_id: Option<u8>, body: &[u8]) -> Vec<u8> {
    let mut descriptor = GENERIC_DESKTOP.to_vec();
    descriptor.extend([0x09, usage]);
    descriptor.extend(APPLICATION_COLLECTION);
    if let Some(id) = report_id {
        descriptor.extend([REPORT_ID_ITEM, id]);
    }
    descriptor.extend(body);
    descriptor.push(END_COLLECTION);
    descriptor
}

#[must_use]
pub fn mouse_descriptor() -> Vec<u8> {
    application(USAGE_MOUSE, None, MOUSE_BODY)
}

#[must_use]
pub fn keyboard_descriptor() -> Vec<u8> {
    application(USAGE_KEYBOARD, None, KEYBOARD_BODY)
}

#[must_use]
pub fn bluetooth_report_map() -> Vec<u8> {
    let mut map = application(USAGE_MOUSE, Some(MOUSE_REPORT_ID), MOUSE_BODY);
    map.extend(application(
        USAGE_KEYBOARD,
        Some(KEYBOARD_REPORT_ID),
        KEYBOARD_BODY,
    ));
    map
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MouseReport {
    pub buttons: u8,
    pub dx: i16,
    pub dy: i16,
    pub wheel: i8,
    pub pan: i8,
}

impl MouseReport {
    #[must_use]
    pub fn bytes(&self) -> [u8; MOUSE_REPORT_LENGTH] {
        let [dx_low, dx_high] = self.dx.to_le_bytes();
        let [dy_low, dy_high] = self.dy.to_le_bytes();
        let [wheel] = self.wheel.to_le_bytes();
        let [pan] = self.pan.to_le_bytes();
        [self.buttons, dx_low, dx_high, dy_low, dy_high, wheel, pan]
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyboardReport {
    pub modifiers: u8,
    pub keys: [u8; KEYS_AT_ONCE],
}

impl KeyboardReport {
    #[must_use]
    pub fn bytes(&self) -> [u8; KEYBOARD_REPORT_LENGTH] {
        let mut bytes = [0; KEYBOARD_REPORT_LENGTH];
        bytes[0] = self.modifiers;
        bytes[2..].copy_from_slice(&self.keys);
        bytes
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Report {
    Mouse(MouseReport),
    Keyboard(KeyboardReport),
}

impl Report {
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        match self {
            Report::Mouse(mouse) => mouse.bytes().to_vec(),
            Report::Keyboard(keyboard) => keyboard.bytes().to_vec(),
        }
    }

    #[must_use]
    pub fn report_id(&self) -> u8 {
        match self {
            Report::Mouse(_) => MOUSE_REPORT_ID,
            Report::Keyboard(_) => KEYBOARD_REPORT_ID,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input_bits(descriptor: &[u8]) -> usize {
        let mut size = 0;
        let mut count = 0;
        let mut bits = 0;
        let mut at = 0;
        while at < descriptor.len() {
            let prefix = descriptor[at];
            let length = match prefix & 0x03 {
                3 => 4,
                other => usize::from(other),
            };
            let data = &descriptor[at + 1..at + 1 + length];
            let value = data
                .iter()
                .rev()
                .fold(0usize, |value, &byte| (value << 8) | usize::from(byte));
            match prefix & 0xfc {
                0x74 => size = value,
                0x94 => count = value,
                0x80 => bits += size * count,
                _ => {}
            }
            at += 1 + length;
        }
        bits
    }

    #[test]
    fn each_report_is_as_long_as_its_descriptor_says() {
        assert_eq!(input_bits(&mouse_descriptor()), MOUSE_REPORT_LENGTH * 8);
        assert_eq!(
            input_bits(&keyboard_descriptor()),
            KEYBOARD_REPORT_LENGTH * 8
        );
    }

    #[test]
    fn collections_are_balanced() {
        for descriptor in [
            mouse_descriptor(),
            keyboard_descriptor(),
            bluetooth_report_map(),
        ] {
            let opened = descriptor.windows(2).filter(|pair| pair[0] == 0xa1).count();
            let closed = descriptor.split(|&byte| byte == END_COLLECTION).count() - 1;
            assert_eq!(opened, closed);
        }
    }

    #[test]
    fn the_bluetooth_map_tags_each_application_with_its_report_id() {
        let map = bluetooth_report_map();
        let mouse = mouse_descriptor();
        assert_eq!(&map[..6], &mouse[..6]);
        assert_eq!(&map[6..8], &[REPORT_ID_ITEM, MOUSE_REPORT_ID]);
        let keyboard_at = mouse.len() + 2;
        assert_eq!(
            &map[keyboard_at + 6..keyboard_at + 8],
            &[REPORT_ID_ITEM, KEYBOARD_REPORT_ID]
        );
        assert_eq!(map.len(), mouse.len() + keyboard_descriptor().len() + 4);
    }

    #[test]
    fn mouse_moves_are_little_endian_and_signed() {
        let report = MouseReport {
            buttons: 0b1_0001,
            dx: -2,
            dy: 300,
            wheel: -1,
            pan: 1,
        };
        assert_eq!(report.bytes(), [0x11, 0xfe, 0xff, 0x2c, 0x01, 0xff, 0x01]);
    }

    #[test]
    fn keyboard_reports_keep_a_reserved_byte() {
        let report = KeyboardReport {
            modifiers: 0x02,
            keys: [0x04, 0, 0, 0, 0, 0],
        };
        assert_eq!(report.bytes(), [0x02, 0, 0x04, 0, 0, 0, 0, 0]);
    }
}
