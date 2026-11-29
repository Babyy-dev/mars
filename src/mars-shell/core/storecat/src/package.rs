use crate::app::Popularity;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AurBuild {
    Source,
    Binary,
    Git,
}

impl AurBuild {
    pub(crate) fn code(self) -> u8 {
        match self {
            AurBuild::Source => 0,
            AurBuild::Binary => 1,
            AurBuild::Git => 2,
        }
    }

    pub(crate) fn from_code(code: u8) -> Option<AurBuild> {
        match code {
            0 => Some(AurBuild::Source),
            1 => Some(AurBuild::Binary),
            2 => Some(AurBuild::Git),
            _ => None,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AurPackage<'a> {
    pub name: &'a str,
    pub summary: &'a str,
    pub popularity: Popularity,
    pub votes: u32,
    pub out_of_date: bool,
    pub build: AurBuild,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PackagePopularity<'a> {
    pub name: &'a str,
    pub popularity: Popularity,
}

const VARIANT_SUFFIXES: [&str; 13] = [
    "bin", "git", "appimage", "nightly", "stable", "beta", "dev", "preview", "svn", "hg",
    "electron", "wayland", "flatpak",
];
const VARIANT_SUFFIX_MARKS: [char; 2] = ['-', '_'];
const MOST_VARIANT_SUFFIXES: usize = 3;
const DESKTOP_FILE_SUFFIX: &str = ".desktop";
const VERSION_MARKS: [char; 3] = ['<', '>', '='];
const DEVELOPMENT_SUFFIXES: [&str; 3] = ["-git", "-svn", "-hg"];
const BINARY_SUFFIX: &str = "-bin";
const VERSION_SEPARATOR: char = '.';

#[must_use]
pub fn stripped_name(package: &str) -> String {
    let mut name = package.to_lowercase();
    for _ in 0..MOST_VARIANT_SUFFIXES {
        let Some(kept) = length_without_variant_suffix(&name) else {
            break;
        };
        name.truncate(kept);
    }
    name
}

fn length_without_variant_suffix(name: &str) -> Option<usize> {
    VARIANT_SUFFIXES.iter().find_map(|suffix| {
        let head = name
            .strip_suffix(suffix)?
            .strip_suffix(VARIANT_SUFFIX_MARKS)?;
        Some(head.len())
    })
}

#[must_use]
pub fn name_key(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

#[must_use]
pub fn package_matches_app(package: &str, app_id: &str, app_name: &str) -> bool {
    let package_key = name_key(&stripped_name(package));
    let id = app_id.strip_suffix(DESKTOP_FILE_SUFFIX).unwrap_or(app_id);
    let last_segment = id.rsplit('.').next().unwrap_or(id);
    !package_key.is_empty()
        && (package_key == name_key(last_segment) || package_key == name_key(app_name))
}

#[must_use]
pub fn package_name_of(entry: &str) -> &str {
    entry.split(VERSION_MARKS).next().unwrap_or(entry)
}

#[must_use]
pub fn version_suffix<'a>(package: &'a str, base: &str) -> Option<&'a str> {
    let rest = package.strip_prefix(base)?;
    let version = match rest.strip_prefix(VARIANT_SUFFIX_MARKS) {
        Some(version) => version,
        None if base.ends_with(|last: char| last.is_ascii_digit()) => return None,
        None => rest,
    };
    let is_version = version.starts_with(|first: char| first.is_ascii_digit())
        && version.ends_with(|last: char| last.is_ascii_digit())
        && version
            .chars()
            .all(|character| character.is_ascii_digit() || character == VERSION_SEPARATOR);
    is_version.then_some(version)
}

#[must_use]
pub fn aur_build_of(package: &str) -> AurBuild {
    if DEVELOPMENT_SUFFIXES
        .iter()
        .any(|suffix| package.ends_with(suffix))
    {
        AurBuild::Git
    } else if package.ends_with(BINARY_SUFFIX) {
        AurBuild::Binary
    } else {
        AurBuild::Source
    }
}

#[must_use]
pub fn is_variant(package: &str, provides: &[String], stripped: &str) -> bool {
    stripped_name(package) == stripped
        && (package.to_lowercase() == stripped
            || provides
                .iter()
                .any(|entry| package_name_of(entry) == stripped))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_package_named_after_another_plus_a_version_gives_that_version() {
        assert_eq!(version_suffix("fltk1.3", "fltk"), Some("1.3"));
        assert_eq!(version_suffix("python311", "python"), Some("311"));
        assert_eq!(version_suffix("foo-2", "foo"), Some("2"));
    }

    #[test]
    fn a_name_that_only_shares_a_prefix_has_no_version() {
        assert_eq!(version_suffix("fltk", "fltk"), None);
        assert_eq!(version_suffix("vimb", "vim"), None);
        assert_eq!(version_suffix("fltk-gui", "fltk"), None);
        assert_eq!(version_suffix("fltk1.", "fltk"), None);
        assert_eq!(version_suffix("x264", "x26"), None);
        assert_eq!(version_suffix("fltk1.3", "gtk"), None);
    }
}
