use std::cmp::Ordering;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use serde_json::{Value, json};

use super::trash::LONGEST_NAME_BYTES;

pub(crate) const NEW_FOLDER: &str = "New folder";
const TAR_COMPRESSIONS: [&str; 7] = ["gz", "bz2", "xz", "zst", "lz", "lz4", "lzma"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NameProblem {
    Empty,
    Slash,
    Dot,
    TooLong,
}

impl NameProblem {
    #[must_use]
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            NameProblem::Empty => "empty",
            NameProblem::Slash => "slash",
            NameProblem::Dot => "dot",
            NameProblem::TooLong => "too_long",
        }
    }
}

#[must_use]
pub(crate) fn problem(name: &OsStr) -> Option<NameProblem> {
    let bytes = name.as_bytes();
    if name.to_str().is_some_and(|text| text.trim().is_empty()) {
        return Some(NameProblem::Empty);
    }
    if bytes.contains(&b'/') || bytes.contains(&0) {
        return Some(NameProblem::Slash);
    }
    if bytes == b"." || bytes == b".." {
        return Some(NameProblem::Dot);
    }
    (bytes.len() > LONGEST_NAME_BYTES).then_some(NameProblem::TooLong)
}

#[must_use]
pub(crate) fn extension(name: &str) -> &str {
    let length = extension_bytes(name.as_bytes()).len();
    &name[name.len() - length..]
}

#[must_use]
pub(crate) fn stem(name: &str) -> &str {
    let extension = extension(name).len();
    if extension == 0 {
        return name;
    }
    &name[..name.len() - extension - 1]
}

#[must_use]
pub(crate) fn extension_bytes(name: &[u8]) -> &[u8] {
    let Some(last_dot) = dot_inside(name) else {
        return b"";
    };
    let (stem, last) = (&name[..last_dot], &name[last_dot + 1..]);
    match dot_inside(stem) {
        Some(middle_dot)
            if stem[middle_dot + 1..].eq_ignore_ascii_case(b"tar")
                && TAR_COMPRESSIONS
                    .iter()
                    .any(|known| last.eq_ignore_ascii_case(known.as_bytes())) =>
        {
            &name[middle_dot + 1..]
        }
        _ => last,
    }
}

fn dot_inside(name: &[u8]) -> Option<usize> {
    name.iter()
        .rposition(|&byte| byte == b'.')
        .filter(|&at| at > 0)
}

#[must_use]
pub(super) fn folder_takes_files(folder: &Path) -> bool {
    folder.is_dir() && rustix::fs::access(folder, rustix::fs::Access::WRITE_OK).is_ok()
}

#[must_use]
pub(super) fn name_check(folder: &Path, name: &str, original: Option<&str>) -> Value {
    let path = folder.join(name);
    let found = path.symlink_metadata().is_ok();
    let extension_change = original
        .map(|original| (extension(original), extension(name)))
        .filter(|(was, now)| !was.eq_ignore_ascii_case(now))
        .map(|(was, now)| json!({"was": was, "now": now}));
    json!({
        "exists": problem(OsStr::new(name)).is_none() && found,
        "is_folder": path.is_dir(),
        "problem": problem(OsStr::new(name)).map(NameProblem::as_str),
        "extension": extension_change,
        "writable": folder_takes_files(folder),
    })
}

#[must_use]
pub(super) fn natural_order(left: &str, right: &str) -> Ordering {
    let mut left = left.chars().peekable();
    let mut right = right.chars().peekable();
    loop {
        match (left.peek().copied(), right.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(a), Some(b)) if a.is_ascii_digit() && b.is_ascii_digit() => {
                let order = number_order(&take_digits(&mut left), &take_digits(&mut right));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(a), Some(b)) => {
                let order = a.to_lowercase().cmp(b.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                left.next();
                right.next();
            }
        }
    }
}

fn take_digits(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut digits = String::new();
    while let Some(digit) = chars.next_if(char::is_ascii_digit) {
        digits.push(digit);
    }
    digits
}

fn number_order(left: &str, right: &str) -> Ordering {
    let left_value = left.trim_start_matches('0');
    let right_value = right.trim_start_matches('0');
    left_value
        .len()
        .cmp(&right_value.len())
        .then_with(|| left_value.cmp(right_value))
        .then_with(|| left.len().cmp(&right.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stem_drops_the_extension_and_keeps_a_compressed_tar_whole() {
        for (name, stem) in [
            ("photos.zip", "photos"),
            ("src.tar.gz", "src"),
            ("src.tar.lz4", "src"),
            ("src.tgz", "src"),
            ("v1.2.7z", "v1.2"),
            ("Makefile", "Makefile"),
            (".zip", ".zip"),
        ] {
            assert_eq!(super::stem(name), stem, "{name}");
        }
    }

    #[test]
    fn digit_runs_compare_as_numbers_and_case_is_ignored() {
        let mut names = vec!["img_10", "IMG_2", "b", "A", "img_02", "img_1"];
        names.sort_by(|a, b| natural_order(a, b));
        assert_eq!(names, ["A", "b", "img_1", "IMG_2", "img_02", "img_10"]);
    }

    #[test]
    fn problems_are_named() {
        assert_eq!(problem(OsStr::new("  ")), Some(NameProblem::Empty));
        assert_eq!(problem(OsStr::new("a/b")), Some(NameProblem::Slash));
        assert_eq!(problem(OsStr::new("..")), Some(NameProblem::Dot));
        assert_eq!(
            problem(OsStr::new(&"x".repeat(256))),
            Some(NameProblem::TooLong)
        );
        assert_eq!(problem(OsStr::new(".hidden")), None);
        assert_eq!(problem(OsStr::from_bytes(b"caf\xe9")), None);
        assert_eq!(
            problem(OsStr::from_bytes(b"a\0b")),
            Some(NameProblem::Slash)
        );
    }

    #[test]
    fn a_leading_dot_is_not_an_extension_and_a_compressed_tar_is_one() {
        assert_eq!(extension(".bashrc"), "");
        assert_eq!(extension("a.tar.gz"), "tar.gz");
        assert_eq!(extension("A.TAR.ZST"), "TAR.ZST");
        assert_eq!(extension(".tar.gz"), "gz");
        assert_eq!(extension("notes.v2.txt"), "txt");
        assert_eq!(extension("notes"), "");
    }
}
