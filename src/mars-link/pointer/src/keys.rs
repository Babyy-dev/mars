use crate::report::KEYS_AT_ONCE;
use crate::report::KeyboardReport;

pub const ESCAPE: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Usage {
    Key(u8),
    Modifier(u8),
}

const KEY_USAGES: &[(u32, u8)] = &[
    (1, 0x29),
    (2, 0x1e),
    (3, 0x1f),
    (4, 0x20),
    (5, 0x21),
    (6, 0x22),
    (7, 0x23),
    (8, 0x24),
    (9, 0x25),
    (10, 0x26),
    (11, 0x27),
    (12, 0x2d),
    (13, 0x2e),
    (14, 0x2a),
    (15, 0x2b),
    (16, 0x14),
    (17, 0x1a),
    (18, 0x08),
    (19, 0x15),
    (20, 0x17),
    (21, 0x1c),
    (22, 0x18),
    (23, 0x0c),
    (24, 0x12),
    (25, 0x13),
    (26, 0x2f),
    (27, 0x30),
    (28, 0x28),
    (30, 0x04),
    (31, 0x16),
    (32, 0x07),
    (33, 0x09),
    (34, 0x0a),
    (35, 0x0b),
    (36, 0x0d),
    (37, 0x0e),
    (38, 0x0f),
    (39, 0x33),
    (40, 0x34),
    (41, 0x35),
    (43, 0x31),
    (44, 0x1d),
    (45, 0x1b),
    (46, 0x06),
    (47, 0x19),
    (48, 0x05),
    (49, 0x11),
    (50, 0x10),
    (51, 0x36),
    (52, 0x37),
    (53, 0x38),
    (55, 0x55),
    (57, 0x2c),
    (58, 0x39),
    (59, 0x3a),
    (60, 0x3b),
    (61, 0x3c),
    (62, 0x3d),
    (63, 0x3e),
    (64, 0x3f),
    (65, 0x40),
    (66, 0x41),
    (67, 0x42),
    (68, 0x43),
    (69, 0x53),
    (70, 0x47),
    (71, 0x5f),
    (72, 0x60),
    (73, 0x61),
    (74, 0x56),
    (75, 0x5c),
    (76, 0x5d),
    (77, 0x5e),
    (78, 0x57),
    (79, 0x59),
    (80, 0x5a),
    (81, 0x5b),
    (82, 0x62),
    (83, 0x63),
    (86, 0x64),
    (87, 0x44),
    (88, 0x45),
    (96, 0x58),
    (98, 0x54),
    (99, 0x46),
    (102, 0x4a),
    (103, 0x52),
    (104, 0x4b),
    (105, 0x50),
    (106, 0x4f),
    (107, 0x4d),
    (108, 0x51),
    (109, 0x4e),
    (110, 0x49),
    (111, 0x4c),
    (119, 0x48),
    (127, 0x65),
];

#[must_use]
pub fn usage(evdev_code: u32) -> Option<Usage> {
    KEY_USAGES
        .iter()
        .find(|(code, _)| *code == evdev_code)
        .map(|&(_, key)| Usage::Key(key))
        .or_else(|| modifier(evdev_code).map(Usage::Modifier))
}

fn modifier(evdev_code: u32) -> Option<u8> {
    let bit = match evdev_code {
        29 => 0x01,
        42 => 0x02,
        56 => 0x04,
        125 => 0x08,
        97 => 0x10,
        54 => 0x20,
        100 => 0x40,
        126 => 0x80,
        _ => return None,
    };
    Some(bit)
}

#[derive(Debug, Default, Clone)]
pub struct HeldKeys {
    modifiers: u8,
    keys: Vec<u8>,
}

impl HeldKeys {
    pub fn press(&mut self, usage: Usage) -> Option<KeyboardReport> {
        match usage {
            Usage::Modifier(bit) => {
                self.modifiers |= bit;
            }
            Usage::Key(key) => {
                if self.keys.contains(&key) || self.keys.len() == KEYS_AT_ONCE {
                    return None;
                }
                self.keys.push(key);
            }
        }
        Some(self.report())
    }

    pub fn release(&mut self, usage: Usage) -> Option<KeyboardReport> {
        match usage {
            Usage::Modifier(bit) => {
                if self.modifiers & bit == 0 {
                    return None;
                }
                self.modifiers &= !bit;
            }
            Usage::Key(key) => {
                let held = self.keys.iter().position(|&held| held == key)?;
                self.keys.remove(held);
            }
        }
        Some(self.report())
    }

    #[must_use]
    pub fn any(&self) -> bool {
        self.modifiers != 0 || !self.keys.is_empty()
    }

    #[must_use]
    pub fn report(&self) -> KeyboardReport {
        let mut keys = [0; KEYS_AT_ONCE];
        keys[..self.keys.len()].copy_from_slice(&self.keys);
        KeyboardReport {
            modifiers: self.modifiers,
            keys,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_digits_and_modifiers_map_to_their_usages() {
        assert_eq!(usage(30), Some(Usage::Key(0x04)));
        assert_eq!(usage(44), Some(Usage::Key(0x1d)));
        assert_eq!(usage(2), Some(Usage::Key(0x1e)));
        assert_eq!(usage(10), Some(Usage::Key(0x26)));
        assert_eq!(usage(11), Some(Usage::Key(0x27)));
        assert_eq!(usage(68), Some(Usage::Key(0x43)));
        assert_eq!(usage(42), Some(Usage::Modifier(0x02)));
        assert_eq!(usage(126), Some(Usage::Modifier(0x80)));
        assert_eq!(usage(ESCAPE), Some(Usage::Key(0x29)));
        assert_eq!(usage(0x110), None);
    }

    #[test]
    fn a_seventh_key_is_dropped_and_releases_free_its_slot() {
        let mut held = HeldKeys::default();
        for key in 0x04..0x0a {
            assert!(held.press(Usage::Key(key)).is_some());
        }
        assert_eq!(held.press(Usage::Key(0x0a)), None);
        let report = held.release(Usage::Key(0x05)).expect("was held");
        assert_eq!(report.keys, [0x04, 0x06, 0x07, 0x08, 0x09, 0]);
        assert_eq!(held.release(Usage::Key(0x05)), None);
    }

    #[test]
    fn a_release_never_seen_pressed_sends_nothing() {
        let mut held = HeldKeys::default();
        assert_eq!(held.release(Usage::Modifier(0x01)), None);
        assert!(!held.any());
        held.press(Usage::Modifier(0x01));
        assert!(held.any());
    }
}
