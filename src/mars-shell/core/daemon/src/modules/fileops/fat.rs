use std::ffi::{OsStr, OsString};
use std::os::fd::AsFd;

use rustix::fs::FsWord;

const MSDOS_MAGIC: FsWord = 0x4d44;
const EXFAT_MAGIC: FsWord = 0x2011_bab0;
const FAT32_LARGEST_FILE: u64 = (4 << 30) - 1;
const UNHELD: &[char] = &['"', '*', ':', '<', '>', '?', '\\', '|'];
const STRIPPED_AT_END: &[char] = &['.', ' '];
const STAND_IN: char = '_';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fat {
    Fat32,
    Exfat,
}

impl Fat {
    #[must_use]
    pub(super) fn of(folder: impl AsFd) -> Option<Fat> {
        rustix::fs::fstatfs(folder)
            .ok()
            .and_then(|facts| Fat::from_magic(facts.f_type))
    }

    #[must_use]
    pub(super) fn from_magic(magic: FsWord) -> Option<Fat> {
        match magic {
            MSDOS_MAGIC => Some(Fat::Fat32),
            EXFAT_MAGIC => Some(Fat::Exfat),
            _ => None,
        }
    }

    #[must_use]
    pub(super) fn largest_file(self) -> Option<u64> {
        (self == Fat::Fat32).then_some(FAT32_LARGEST_FILE)
    }
}

fn unheld(letter: char) -> bool {
    letter < ' ' || UNHELD.contains(&letter)
}

#[must_use]
pub(super) fn proposed_name(name: &OsStr) -> Option<OsString> {
    let fits = name
        .to_str()
        .is_some_and(|text| !text.contains(unheld) && !text.ends_with(STRIPPED_AT_END));
    if fits {
        return None;
    }
    let replaced: String = name
        .to_string_lossy()
        .chars()
        .map(|letter| if unheld(letter) { STAND_IN } else { letter })
        .collect();
    let trimmed = replaced.trim_end_matches(STRIPPED_AT_END);
    Some(if trimmed.is_empty() {
        OsString::from(STAND_IN.to_string())
    } else {
        OsString::from(trimmed)
    })
}

#[cfg(test)]
mod tests {
    use std::os::unix::ffi::OsStrExt;

    use super::*;

    fn proposed(name: &[u8]) -> Option<String> {
        proposed_name(OsStr::from_bytes(name)).map(|name| name.to_string_lossy().into_owned())
    }

    #[test]
    fn names_fat_cant_hold_get_a_name_it_can() {
        assert_eq!(proposed(b"Report 2024.pdf"), None);
        assert_eq!(proposed(b".hidden"), None);
        assert_eq!(proposed(b"caf\xc3\xa9.txt"), None);
        assert_eq!(proposed(b"a:b.txt").as_deref(), Some("a_b.txt"));
        assert_eq!(
            proposed(b"what? \"really\" <x>|y*\\z").as_deref(),
            Some("what_ _really_ _x__y__z")
        );
        assert_eq!(proposed(b"tab\there").as_deref(), Some("tab_here"));
        assert_eq!(
            proposed(b"ends with dot.").as_deref(),
            Some("ends with dot")
        );
        assert_eq!(proposed(b"spaces . ").as_deref(), Some("spaces"));
        assert_eq!(proposed(b"...").as_deref(), Some("_"));
        assert_eq!(proposed(b"bad\xffbyte").as_deref(), Some("bad\u{fffd}byte"));
    }

    #[test]
    fn only_fat32_has_a_file_size_ceiling() {
        assert_eq!(Fat::from_magic(0x4d44), Some(Fat::Fat32));
        assert_eq!(Fat::from_magic(0x2011_bab0), Some(Fat::Exfat));
        assert_eq!(Fat::from_magic(0xef53), None);
        assert_eq!(Fat::Fat32.largest_file(), Some((4 << 30) - 1));
        assert_eq!(Fat::Exfat.largest_file(), None);
    }
}
