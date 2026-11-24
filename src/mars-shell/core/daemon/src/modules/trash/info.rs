use std::ffi::OsStr;
use std::fs;
use std::io::Read as _;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf};

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;

use super::roots::Root;
use crate::util::file_uri;

const GROUP: &str = "[Trash Info]";
const LARGEST_INFO_BYTES: u64 = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TrashInfo {
    pub original: Option<PathBuf>,
    pub deleted: Option<Timestamp>,
}

#[must_use]
pub(super) fn read(info_file: &Path, root: &Root, zone: &TimeZone) -> Option<TrashInfo> {
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits().cast_signed())
        .open(info_file)
        .ok()?;
    let mut bytes = Vec::new();
    file.take(LARGEST_INFO_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > LARGEST_INFO_BYTES {
        return None;
    }
    parse(&String::from_utf8_lossy(&bytes), root, zone)
}

#[must_use]
pub(super) fn parse(text: &str, root: &Root, zone: &TimeZone) -> Option<TrashInfo> {
    let mut lines = text.lines().map(|line| line.trim_end_matches('\r'));
    lines.by_ref().find(|line| *line == GROUP)?;
    let mut info = TrashInfo {
        original: None,
        deleted: None,
    };
    for line in lines.take_while(|line| !line.starts_with('[')) {
        if let Some(recorded) = line.strip_prefix("Path=") {
            info.original = original(&file_uri::percent_decode(recorded), root);
        } else if let Some(date) = line.strip_prefix("DeletionDate=") {
            info.deleted = deleted(date, zone);
        }
    }
    Some(info)
}

fn deleted(date: &str, zone: &TimeZone) -> Option<Timestamp> {
    let local: DateTime = date.trim().parse().ok()?;
    Some(local.to_zoned(zone.clone()).ok()?.timestamp())
}

fn original(recorded: &[u8], root: &Root) -> Option<PathBuf> {
    if recorded.is_empty() || recorded.contains(&0) {
        return None;
    }
    let recorded = Path::new(OsStr::from_bytes(recorded));
    let path = match root {
        Root::Home if recorded.is_absolute() => normalised(recorded)?,
        Root::Home => return None,
        Root::Drive(top) | Root::Leftovers(top) => {
            normalised(&top.join(recorded)).filter(|path| path.starts_with(top) && path != top)?
        }
    };
    path.file_name().is_some().then_some(path)
}

fn normalised(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::RootDir => out.push("/"),
            Component::Normal(name) => out.push(name),
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() || out.as_os_str().is_empty() {
                    return None;
                }
            }
            Component::Prefix(_) => return None,
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(text: &str) -> Option<TrashInfo> {
        parse(text, &Root::Home, &TimeZone::UTC)
    }

    fn stick(text: &str) -> Option<TrashInfo> {
        parse(
            text,
            &Root::Drive(PathBuf::from("/run/media/me/Stick")),
            &TimeZone::UTC,
        )
    }

    fn original_of(info: Option<TrashInfo>) -> Option<PathBuf> {
        info.expect("the text has a [Trash Info] group").original
    }

    #[test]
    fn percent_encoded_paths_decode_to_their_raw_bytes() {
        let info =
            home("[Trash Info]\nPath=/home/me/a%20b%3B.txt\nDeletionDate=2026-11-22T10:20:30\n");
        assert_eq!(
            info,
            Some(TrashInfo {
                original: Some(PathBuf::from("/home/me/a b;.txt")),
                deleted: Some("2026-11-22T10:20:30Z".parse().unwrap()),
            })
        );
        let raw = original_of(stick("[Trash Info]\nPath=l%E9n%3B.txt\n")).unwrap();
        assert_eq!(
            raw.as_os_str().as_bytes(),
            b"/run/media/me/Stick/l\xe9n;.txt"
        );
    }

    #[test]
    fn the_date_is_read_in_the_given_zone() {
        let zone = TimeZone::fixed(jiff::tz::offset(2));
        let info = parse(
            "[Trash Info]\r\nPath=/a\r\nDeletionDate=2026-01-02T03:04:05\r\n",
            &Root::Home,
            &zone,
        )
        .unwrap();
        assert_eq!(info.deleted, Some("2026-01-02T01:04:05Z".parse().unwrap()));
        assert_eq!(info.original, Some(PathBuf::from("/a")));
    }

    #[test]
    fn a_missing_or_garbled_date_is_unknown_but_the_path_stays() {
        for text in [
            "[Trash Info]\nPath=/home/me/a\n",
            "[Trash Info]\nPath=/home/me/a\nDeletionDate=yesterday\n",
        ] {
            let info = home(text).unwrap();
            assert_eq!(info.deleted, None, "{text}");
            assert_eq!(info.original, Some(PathBuf::from("/home/me/a")));
        }
    }

    #[test]
    fn text_without_the_group_is_no_info() {
        assert_eq!(home("Path=/home/me/a\n"), None);
        assert_eq!(home(""), None);
        assert_eq!(
            original_of(home("[Trash Info]\n[Other]\nPath=/home/me/a\n")),
            None
        );
    }

    #[test]
    fn a_drive_path_is_relative_to_its_top_or_already_under_it() {
        assert_eq!(
            original_of(stick("[Trash Info]\nPath=docs/./a.txt\n")),
            Some(PathBuf::from("/run/media/me/Stick/docs/a.txt"))
        );
        assert_eq!(
            original_of(stick("[Trash Info]\nPath=/run/media/me/Stick/a.txt\n")),
            Some(PathBuf::from("/run/media/me/Stick/a.txt"))
        );
    }

    #[test]
    fn paths_that_leave_their_trash_root_have_no_original() {
        for text in [
            "[Trash Info]\nPath=../../../../home/me/.bashrc\n",
            "[Trash Info]\nPath=docs/../../Other/a\n",
            "[Trash Info]\nPath=/home/me/.bashrc\n",
            "[Trash Info]\nPath=\n",
            "[Trash Info]\nPath=.\n",
            "[Trash Info]\nPath=a%00b\n",
        ] {
            assert_eq!(original_of(stick(text)), None, "{text}");
        }
        assert_eq!(original_of(home("[Trash Info]\nPath=relative/a\n")), None);
        assert_eq!(original_of(home("[Trash Info]\nPath=/../\n")), None);
    }
}
