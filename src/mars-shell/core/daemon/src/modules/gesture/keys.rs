use std::fs;
use std::fs::File;
use std::path::PathBuf;

use rustix::ioctl;

use crate::util::system_root;

const KEY_LEFTCTRL: usize = 29;
const KEY_LEFTSHIFT: usize = 42;
const KEY_RIGHTSHIFT: usize = 54;
const KEY_LEFTALT: usize = 56;
const KEY_CAPSLOCK: usize = 58;
const KEY_RIGHTCTRL: usize = 97;
const KEY_RIGHTALT: usize = 100;
const KEY_LEFTMETA: usize = 125;
const KEY_RIGHTMETA: usize = 126;
const SUPER_KEYS: [usize; 2] = [KEY_LEFTMETA, KEY_RIGHTMETA];
const MODIFIER_KEYS: [usize; 9] = [
    KEY_LEFTCTRL,
    KEY_RIGHTCTRL,
    KEY_LEFTSHIFT,
    KEY_RIGHTSHIFT,
    KEY_LEFTALT,
    KEY_RIGHTALT,
    KEY_CAPSLOCK,
    KEY_LEFTMETA,
    KEY_RIGHTMETA,
];
const KEY_BYTES: usize = 96;
const EVIOCGKEY: ioctl::Opcode = ioctl::opcode::read::<[u8; KEY_BYTES]>(b'E', 0x18);

fn held(keys: &[u8; KEY_BYTES], key: usize) -> bool {
    keys[key / 8] & (1 << (key % 8)) != 0
}

fn device_paths() -> Vec<PathBuf> {
    let root = system_root();
    fs::read_dir(root.join("dev/input"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("event"))
        })
        .collect()
}

fn pressed_on(path: &PathBuf) -> Option<[u8; KEY_BYTES]> {
    let device = File::open(path).ok()?;
    // SAFETY: EVIOCGKEY fills a KEY_MAX-bit array of the device's held keys, KEY_BYTES long.
    unsafe { ioctl::ioctl(&device, ioctl::Getter::<EVIOCGKEY, [u8; KEY_BYTES]>::new()) }.ok()
}

fn any_held(wanted: &[usize]) -> bool {
    device_paths()
        .iter()
        .filter_map(pressed_on)
        .any(|keys| wanted.iter().any(|key| held(&keys, *key)))
}

#[must_use]
pub(super) fn super_held() -> bool {
    any_held(&SUPER_KEYS)
}

#[must_use]
pub(super) fn modifier_held() -> bool {
    any_held(&MODIFIER_KEYS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_held_when_its_bit_is_set() {
        let mut keys = [0u8; KEY_BYTES];
        keys[KEY_LEFTMETA / 8] |= 1 << (KEY_LEFTMETA % 8);
        assert!(held(&keys, KEY_LEFTMETA));
        assert!(!held(&keys, KEY_RIGHTMETA));
        assert!(!held(&keys, KEY_LEFTMETA - 1));
    }
}
