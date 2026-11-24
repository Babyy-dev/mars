use rustix::fs::FileType;
use serde_json::{Map, Value, json};

pub(crate) const ALL_BITS: u32 = 0o777;
pub(crate) const READ: u32 = 0o444;
pub(crate) const WRITE: u32 = 0o222;
pub(crate) const EXECUTE: u32 = 0o111;
const OWNER_EXECUTE: u32 = 0o100;

pub(crate) const PEOPLE: [(&str, u32); 3] = [("owner", 0o700), ("group", 0o070), ("other", 0o007)];

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Level {
    Write,
    Read,
    WriteOnly,
    None,
}

impl Level {
    #[must_use]
    pub(crate) fn of(mode: u32, people: u32) -> Level {
        let readable = mode & people & READ != 0;
        let writable = mode & people & WRITE != 0;
        match (readable, writable) {
            (true, true) => Level::Write,
            (true, false) => Level::Read,
            (false, true) => Level::WriteOnly,
            (false, false) => Level::None,
        }
    }

    #[must_use]
    pub(crate) fn bits(self) -> u32 {
        match self {
            Level::Write => READ | WRITE,
            Level::Read => READ,
            Level::WriteOnly => WRITE,
            Level::None => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ItemKind {
    Folder,
    File,
    Link,
    Other,
}

impl ItemKind {
    #[must_use]
    pub(crate) fn of(mode: u32) -> ItemKind {
        match FileType::from_raw_mode(mode) {
            FileType::Directory => ItemKind::Folder,
            FileType::RegularFile => ItemKind::File,
            FileType::Symlink => ItemKind::Link,
            _ => ItemKind::Other,
        }
    }

    #[must_use]
    pub(crate) fn name(self) -> &'static str {
        match self {
            ItemKind::Folder => "folder",
            ItemKind::File => "file",
            ItemKind::Link => "link",
            ItemKind::Other => "other",
        }
    }
}

#[must_use]
pub(crate) fn searchable(mode: u32) -> u32 {
    mode | (mode & READ) >> 2
}

#[must_use]
pub(crate) fn runnable(mode: u32) -> u32 {
    searchable(mode) & EXECUTE | mode | OWNER_EXECUTE
}

#[must_use]
pub(crate) fn levels(mode: u32) -> Value {
    PEOPLE
        .into_iter()
        .map(|(who, people)| (who.to_string(), json!(Level::of(mode, people))))
        .collect::<Map<_, _>>()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_read_the_read_and_write_bits_of_each_class() {
        assert_eq!(
            levels(0o640),
            json!({"owner": "write", "group": "read", "other": "none"})
        );
        assert_eq!(Level::of(0o020, 0o070), Level::WriteOnly);
        assert_eq!(Level::of(0o751, 0o007), Level::None);
    }

    #[test]
    fn running_is_given_to_the_owner_and_to_whoever_can_read() {
        assert_eq!(runnable(0o644), 0o755);
        assert_eq!(runnable(0o600), 0o700);
        assert_eq!(runnable(0o240), 0o350);
        assert_eq!(runnable(0o601), 0o701);
    }

    #[test]
    fn searching_follows_reading() {
        assert_eq!(searchable(0o640), 0o750);
        assert_eq!(searchable(0o200), 0o200);
    }
}
