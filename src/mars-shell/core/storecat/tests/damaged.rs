use std::fs;
use std::path::PathBuf;
use std::time::UNIX_EPOCH;

use mars_store_catalog::App;
use mars_store_catalog::AppEntry;
use mars_store_catalog::AppIndex;
use mars_store_catalog::Brand;
use mars_store_catalog::Catalog;
use mars_store_catalog::CatalogError;
use mars_store_catalog::Categories;
use mars_store_catalog::Category;
use mars_store_catalog::Contents;
use mars_store_catalog::Details;
use mars_store_catalog::Kind;
use mars_store_catalog::Link;
use mars_store_catalog::Popularity;
use mars_store_catalog::Source;
use mars_store_catalog::Today;
use mars_store_catalog::verify;
use mars_store_catalog::write;

const HEADER_LEN: usize = 64;
const SECTION_ENTRY_LEN: usize = 12;
const APPS_KIND: u32 = 2;
const CATEGORIES_KIND: u32 = 4;
const APP_COLD_AT: usize = 48;
const APP_FLAGS_AT: usize = 57;
const APP_BRAND_AT: usize = 58;
const FLAG_BRAND: u8 = 1 << 1;

fn catalog_file() -> Vec<u8> {
    let categories = vec!["Graphics", "RasterGraphics"];
    let app = App {
        id: "org.kde.krita",
        name: "Krita",
        summary: "Paints pictures",
        package: "krita",
        icon: None,
        popularity: Popularity::from_percent(5.0),
        categories: Categories::of(&categories),
        source: Source::Repo,
        link: Link::Id,
        kind: Kind::Bare,
        full_page: false,
        brand: None,
    };
    let details = Details {
        description: vec!["Paint."],
        categories,
        ..Details::default()
    };
    let contents = Contents {
        built: UNIX_EPOCH,
        apps: vec![AppEntry {
            app,
            search: "krita",
            details,
        }],
        today: Today::default(),
        aur: Vec::new(),
        popularity: Vec::new(),
    };
    write(&contents).expect("the fixture is a valid catalog")
}

fn open(name: &str, file: &[u8]) -> Result<Catalog, CatalogError> {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("damaged-{name}.mcat"));
    fs::write(&path, file).expect("tmp dir");
    Catalog::open(&path)
}

fn section_start(file: &[u8], kind: u32) -> usize {
    let entries = file[HEADER_LEN..].chunks_exact(SECTION_ENTRY_LEN);
    let entry = entries
        .take(10)
        .find(|entry| u32::from_le_bytes(entry[..4].try_into().expect("4 bytes")) == kind)
        .expect("the fixture has every section");
    let start = u32::from_le_bytes(entry[4..8].try_into().expect("4 bytes"));
    usize::try_from(start).expect("u32 fits usize")
}

fn overwrite_u32(file: &mut [u8], at: usize, value: u32) {
    file[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn first_app() -> AppIndex {
    AppIndex::try_from(0_usize).expect("zero fits")
}

#[test]
fn the_fixture_opens() {
    let catalog = open("fixture", &catalog_file()).unwrap();
    assert_eq!(catalog.app(first_app()).unwrap().name, "Krita");
}

#[test]
fn a_brand_written_before_dark_brands_serves_both_themes() {
    let mut file = catalog_file();
    let record = section_start(&file, APPS_KIND);
    file[record + APP_FLAGS_AT] |= FLAG_BRAND;
    file[record + APP_BRAND_AT..record + APP_BRAND_AT + 3].copy_from_slice(&[1, 2, 3]);
    let catalog = open("light-brand-only", &file).unwrap();
    assert_eq!(
        catalog.app(first_app()).unwrap().brand,
        Some(Brand {
            light: [1, 2, 3],
            dark: [1, 2, 3],
        })
    );
}

#[test]
fn every_truncation_is_refused() {
    let file = catalog_file();
    let near_end = file.len() - 40..file.len();
    for len in (0..file.len()).step_by(7).chain(near_end) {
        assert!(
            open("truncated", &file[..len]).is_err(),
            "a file cut to {len} bytes opened"
        );
    }
}

#[test]
fn an_empty_file_is_refused() {
    assert!(matches!(open("empty", &[]), Err(CatalogError::NotACatalog)));
}

#[test]
fn another_file_kind_is_refused() {
    let mut file = catalog_file();
    file[..8].copy_from_slice(b"NOTACAT\0");
    assert!(matches!(
        open("magic", &file),
        Err(CatalogError::NotACatalog)
    ));
}

#[test]
fn an_unknown_format_is_refused() {
    let mut file = catalog_file();
    overwrite_u32(&mut file, 8, 2);
    assert!(matches!(
        open("format", &file),
        Err(CatalogError::UnknownFormat(2))
    ));
}

#[test]
fn a_section_past_the_end_is_refused() {
    let mut file = catalog_file();
    overwrite_u32(&mut file, HEADER_LEN + 4, u32::MAX - 8);
    assert!(matches!(
        open("section", &file),
        Err(CatalogError::Damaged(_))
    ));
}

#[test]
fn a_text_past_the_strings_is_an_error() {
    let mut file = catalog_file();
    let name_len_at = section_start(&file, APPS_KIND) + 8 + 4;
    overwrite_u32(&mut file, name_len_at, u32::MAX);
    let catalog = open("text", &file).unwrap();
    assert!(matches!(
        catalog.app(first_app()),
        Err(CatalogError::Damaged(_))
    ));
}

#[test]
fn cold_data_past_its_section_is_an_error() {
    let mut file = catalog_file();
    let cold_at = section_start(&file, APPS_KIND) + APP_COLD_AT;
    overwrite_u32(&mut file, cold_at, u32::MAX);
    let catalog = open("cold", &file).unwrap();
    assert!(catalog.app(first_app()).is_ok());
    assert!(matches!(
        catalog.details(first_app()),
        Err(CatalogError::Damaged(_))
    ));
}

#[test]
fn a_list_past_the_lists_is_an_error() {
    let mut file = catalog_file();
    let graphics_count_at = section_start(&file, CATEGORIES_KIND) + 4;
    overwrite_u32(&mut file, graphics_count_at, u32::MAX);
    let catalog = open("list", &file).unwrap();
    assert!(matches!(
        catalog.category(Category::Graphics),
        Err(CatalogError::Damaged(_))
    ));
}

#[test]
fn a_changed_byte_fails_the_checksum() {
    let mut file = catalog_file();
    assert!(verify(&file).is_ok());
    file[HEADER_LEN] ^= 1;
    assert!(matches!(verify(&file), Err(CatalogError::ChecksumMismatch)));
}
