use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

pub const CATALOG_URL: &str =
    "https://github.com/marsian83/mars-store-data/releases/download/catalog/catalog-v1.mcat.gz";

pub(crate) const MAGIC: [u8; 8] = *b"MARSCAT\0";
pub(crate) const FORMAT: u32 = 1;

pub(crate) const HEADER_LEN: usize = 64;
pub(crate) const SECTION_ENTRY_LEN: usize = 12;
pub(crate) const TRAILER_LEN: usize = 32;

pub(crate) const APP_LEN: usize = 64;
pub(crate) const APP_COLD_AT: usize = 48;
pub(crate) const APP_COLD_LEN: usize = 4;
pub(crate) const STR_REF_LEN: usize = 8;
pub(crate) const LIST_REF_LEN: usize = 8;
pub(crate) const LIST_ITEM_LEN: usize = 4;
pub(crate) const SUBCATEGORY_LEN: usize = 28;
pub(crate) const AUR_LEN: usize = 24;
pub(crate) const AUR_PAD_LEN: usize = 1;
pub(crate) const POPULARITY_LEN: usize = 12;

pub(crate) const NO_APP: u32 = u32::MAX;

pub(crate) const FLAG_RICH: u8 = 1;
pub(crate) const FLAG_BRAND: u8 = 1 << 1;
pub(crate) const FLAG_FULL_PAGE: u8 = 1 << 2;
pub(crate) const FLAG_BRAND_DARK: u8 = 1 << 3;
pub(crate) const FLAG_OUT_OF_DATE: u8 = 1;
pub(crate) const AUR_BUILD_SHIFT: u8 = 1;
pub(crate) const VARIANT_JOINS: u32 = 0;
pub(crate) const VARIANT_ALONE: u32 = 1;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Section {
    Strings,
    Apps,
    Search,
    Categories,
    Subcategories,
    Today,
    Aur,
    Popularity,
    Cold,
    Lists,
}

impl Section {
    pub(crate) const ALL: [Section; 10] = [
        Section::Apps,
        Section::Search,
        Section::Categories,
        Section::Subcategories,
        Section::Today,
        Section::Lists,
        Section::Aur,
        Section::Popularity,
        Section::Strings,
        Section::Cold,
    ];

    pub(crate) fn kind(self) -> u32 {
        match self {
            Section::Strings => 1,
            Section::Apps => 2,
            Section::Search => 3,
            Section::Categories => 4,
            Section::Subcategories => 5,
            Section::Today => 6,
            Section::Aur => 7,
            Section::Popularity => 8,
            Section::Cold => 9,
            Section::Lists => 10,
        }
    }

    pub(crate) fn of_kind(kind: u32) -> Option<Section> {
        Section::ALL
            .into_iter()
            .find(|section| section.kind() == kind)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct StrRef {
    pub(crate) offset: u32,
    pub(crate) len: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct ListRef {
    pub(crate) start: u32,
    pub(crate) count: u32,
}

pub(crate) fn widen(value: u32) -> usize {
    usize::try_from(value).expect("usize holds every u32 on Linux targets")
}

pub(crate) fn unix_seconds(time: SystemTime) -> Option<i64> {
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_secs()).ok(),
        Err(before) => i64::try_from(before.duration().as_secs())
            .ok()
            .map(|seconds| -seconds),
    }
}

pub(crate) fn from_unix_seconds(seconds: i64) -> Option<SystemTime> {
    let distance = Duration::from_secs(seconds.unsigned_abs());
    if seconds >= 0 {
        UNIX_EPOCH.checked_add(distance)
    } else {
        UNIX_EPOCH.checked_sub(distance)
    }
}
