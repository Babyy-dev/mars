use std::fmt;
use std::num::TryFromIntError;
use std::time::SystemTime;

use crate::category::Categories;
use crate::layout;

pub const ICON_URL: &str =
    "https://raw.githubusercontent.com/marsian83/mars-store-data/main/icons/";

const ICON_HASH_LEN: usize = 16;
const BASIS_POINTS_PER_PERCENT: f64 = 100.0;
const ALL_BASIS_POINTS: f64 = 10_000.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct AppIndex(pub(crate) u32);

impl AppIndex {
    #[must_use]
    pub fn position(self) -> usize {
        layout::widen(self.0)
    }
}

impl TryFrom<usize> for AppIndex {
    type Error = TryFromIntError;

    fn try_from(position: usize) -> Result<AppIndex, TryFromIntError> {
        u32::try_from(position).map(AppIndex)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct IconHash(pub(crate) [u8; ICON_HASH_LEN]);

impl IconHash {
    #[must_use]
    pub fn of_png(png: &[u8]) -> IconHash {
        use sha2::Digest;
        let digest = sha2::Sha256::digest(png);
        let mut hash = [0; ICON_HASH_LEN];
        hash.copy_from_slice(&digest[..ICON_HASH_LEN]);
        IconHash(hash)
    }

    #[must_use]
    pub fn file_name(self) -> String {
        format!("{self}.png")
    }

    #[must_use]
    pub fn url(self) -> String {
        format!("{ICON_URL}{}", self.file_name())
    }

    pub(crate) fn from_stored(stored: [u8; ICON_HASH_LEN]) -> Option<IconHash> {
        (stored != [0; ICON_HASH_LEN]).then_some(IconHash(stored))
    }
}

impl fmt::Display for IconHash {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(formatter, "{byte:02x}")?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Popularity(pub(crate) u16);

impl Popularity {
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "rounded and clamped to 0..=10000 first"
    )]
    pub fn from_percent(percent: f64) -> Popularity {
        let basis_points = (percent * BASIS_POINTS_PER_PERCENT)
            .round()
            .clamp(0.0, ALL_BASIS_POINTS);
        Popularity(basis_points as u16)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Brand {
    pub light: [u8; 3],
    pub dark: [u8; 3],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Repo,
    Aur,
}

impl Source {
    pub(crate) fn code(self) -> u8 {
        match self {
            Source::Repo => 0,
            Source::Aur => 1,
        }
    }

    pub(crate) fn from_code(code: u8) -> Option<Source> {
        match code {
            0 => Some(Source::Repo),
            1 => Some(Source::Aur),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Link {
    Id,
    UrlName,
    Curated,
}

impl Link {
    pub(crate) fn code(self) -> u8 {
        match self {
            Link::Id => 0,
            Link::UrlName => 1,
            Link::Curated => 2,
        }
    }

    pub(crate) fn from_code(code: u8) -> Option<Link> {
        match code {
            0 => Some(Link::Id),
            1 => Some(Link::UrlName),
            2 => Some(Link::Curated),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Rich,
    Bare,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct App<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub summary: &'a str,
    pub package: &'a str,
    pub icon: Option<IconHash>,
    pub popularity: Popularity,
    pub categories: Categories,
    pub source: Source,
    pub link: Link,
    pub kind: Kind,
    pub full_page: bool,
    pub brand: Option<Brand>,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Details<'a> {
    pub description: Vec<&'a str>,
    pub developer: Option<&'a str>,
    pub licence: Option<&'a str>,
    pub homepage: Option<&'a str>,
    pub desktop_id: Option<&'a str>,
    pub flathub_id: Option<&'a str>,
    pub categories: Vec<&'a str>,
    pub screenshots: Vec<Screenshot<'a>>,
    pub releases: Vec<Release<'a>>,
    pub variant_fixes: Vec<VariantFix<'a>>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Screenshot<'a> {
    pub url: &'a str,
    pub width: u32,
    pub height: u32,
    pub blurhash: &'a str,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Release<'a> {
    pub version: &'a str,
    pub date: SystemTime,
    pub text: &'a str,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VariantFix<'a> {
    Joins(&'a str),
    Alone(&'a str),
}
