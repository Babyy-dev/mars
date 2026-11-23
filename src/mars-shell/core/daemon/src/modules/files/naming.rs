use std::cmp::Ordering;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

const LONGEST_NAME_BYTES: usize = 255;
pub(crate) const NEW_FOLDER: &str = "New folder";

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
pub(crate) fn problem(name: &str) -> Option<NameProblem> {
    if name.trim().is_empty() {
        return Some(NameProblem::Empty);
    }
    if name.contains(['/', '\0']) {
        return Some(NameProblem::Slash);
    }
    if name == "." || name == ".." {
        return Some(NameProblem::Dot);
    }
    (name.len() > LONGEST_NAME_BYTES).then_some(NameProblem::TooLong)
}

#[must_use]
pub(crate) fn extension(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => extension,
        _ => "",
    }
}

#[must_use]
pub(super) fn name_check(folder: &Path, name: &str, original: Option<&str>) -> Value {
    let found = folder.join(name).symlink_metadata().ok();
    let extension_change = original
        .map(|original| (extension(original), extension(name)))
        .filter(|(was, now)| !was.eq_ignore_ascii_case(now))
        .map(|(was, now)| json!({"was": was, "now": now}));
    json!({
        "exists": problem(name).is_none() && found.is_some(),
        "is_folder": found.is_some_and(|metadata| metadata.is_dir()),
        "problem": problem(name).map(NameProblem::as_str),
        "extension": extension_change,
    })
}

pub(crate) fn made_new_folder(folder: &Path) -> std::io::Result<PathBuf> {
    let mut number = 1;
    loop {
        let name = if number == 1 {
            NEW_FOLDER.to_string()
        } else {
            format!("{NEW_FOLDER} {number}")
        };
        let path = folder.join(name);
        match std::fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => number += 1,
            Err(error) => return Err(error),
        }
    }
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
    fn digit_runs_compare_as_numbers_and_case_is_ignored() {
        let mut names = vec!["img_10", "IMG_2", "b", "A", "img_02", "img_1"];
        names.sort_by(|a, b| natural_order(a, b));
        assert_eq!(names, ["A", "b", "img_1", "IMG_2", "img_02", "img_10"]);
    }

    #[test]
    fn problems_are_named() {
        assert_eq!(problem("  "), Some(NameProblem::Empty));
        assert_eq!(problem("a/b"), Some(NameProblem::Slash));
        assert_eq!(problem(".."), Some(NameProblem::Dot));
        assert_eq!(problem(&"x".repeat(256)), Some(NameProblem::TooLong));
        assert_eq!(problem(".hidden"), None);
    }

    #[test]
    fn a_leading_dot_is_not_an_extension() {
        assert_eq!(extension(".bashrc"), "");
        assert_eq!(extension("a.tar.gz"), "gz");
        assert_eq!(extension("notes"), "");
    }
}
