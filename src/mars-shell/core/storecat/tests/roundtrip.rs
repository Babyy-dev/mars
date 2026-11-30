use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use mars_store_catalog::App;
use mars_store_catalog::AppEntry;
use mars_store_catalog::AppIndex;
use mars_store_catalog::AurBuild;
use mars_store_catalog::AurPackage;
use mars_store_catalog::Brand;
use mars_store_catalog::Catalog;
use mars_store_catalog::Categories;
use mars_store_catalog::Category;
use mars_store_catalog::Contents;
use mars_store_catalog::Details;
use mars_store_catalog::IconHash;
use mars_store_catalog::Kind;
use mars_store_catalog::Link;
use mars_store_catalog::PackagePopularity;
use mars_store_catalog::Popularity;
use mars_store_catalog::Recent;
use mars_store_catalog::Release;
use mars_store_catalog::Screenshot;
use mars_store_catalog::Source;
use mars_store_catalog::Today;
use mars_store_catalog::TodayList;
use mars_store_catalog::VariantFix;
use mars_store_catalog::verify;
use mars_store_catalog::write;

const SECONDS_PER_DAY: u64 = 86_400;

fn at_day(day: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(day * SECONDS_PER_DAY)
}

fn index(position: usize) -> AppIndex {
    AppIndex::try_from(position).expect("test positions fit in u32")
}

fn app(id: &'static str, name: &'static str, percent: f64, ids: &[&str]) -> App<'static> {
    App {
        id,
        name,
        summary: "Edits pictures",
        package: name,
        icon: None,
        popularity: Popularity::from_percent(percent),
        categories: Categories::of(ids),
        source: Source::Repo,
        link: Link::Id,
        kind: Kind::Bare,
        full_page: false,
        brand: None,
    }
}

fn entry(app: App<'static>, categories: Vec<&'static str>) -> AppEntry<'static> {
    AppEntry {
        app,
        search: "",
        details: Details {
            categories,
            ..Details::default()
        },
    }
}

fn rich_entry() -> AppEntry<'static> {
    let categories = vec!["Graphics", "RasterGraphics", "Photography", "GTK"];
    let mut app = app("org.gimp.GIMP", "gimp", 12.5, &categories);
    app.icon = Some(IconHash::of_png(b"gimp icon"));
    app.kind = Kind::Rich;
    app.full_page = true;
    app.brand = Some(Brand {
        light: [0x5c, 0x55, 0x4e],
        dark: [0x2e, 0x2a, 0x27],
    });
    app.source = Source::Aur;
    app.link = Link::Curated;
    AppEntry {
        app,
        search: "gimp gnu image manipulation program graphics photography",
        details: Details {
            description: vec!["Edit photos.", "Paint pictures."],
            developer: Some("The GIMP team"),
            licence: Some("GPL 3.0 or later"),
            homepage: Some("gimp.org"),
            desktop_id: Some("gimp.desktop"),
            flathub_id: Some("org.gimp.GIMP"),
            categories,
            screenshots: vec![Screenshot {
                url: "https://example.org/shot.png",
                width: 1280,
                height: 720,
                blurhash: "LEHV6nWB2yk8",
            }],
            releases: vec![Release {
                version: "3.0.4",
                date: at_day(20_000),
                text: "Fixes.",
            }],
            variant_fixes: vec![
                VariantFix::Joins("gimp-devel"),
                VariantFix::Alone("gimp-git"),
            ],
        },
    }
}

fn aur_packages() -> Vec<AurPackage<'static>> {
    vec![
        AurPackage {
            name: "localsend",
            summary: "Share files nearby",
            popularity: Popularity::from_percent(0.8),
            votes: 310,
            out_of_date: false,
            build: AurBuild::Source,
        },
        AurPackage {
            name: "localsend-bin",
            summary: "Share files nearby",
            popularity: Popularity::from_percent(1.2),
            votes: 120,
            out_of_date: true,
            build: AurBuild::Binary,
        },
    ]
}

fn package_popularity() -> Vec<PackagePopularity<'static>> {
    vec![
        PackagePopularity {
            name: "bash",
            popularity: Popularity::from_percent(100.0),
        },
        PackagePopularity {
            name: "zlib",
            popularity: Popularity::from_percent(99.5),
        },
    ]
}

fn contents() -> Contents<'static> {
    let apps = vec![
        entry(
            app(
                "a.Darktable",
                "darktable",
                3.0,
                &["Graphics", "Photography"],
            ),
            vec!["Graphics", "Photography", "RasterGraphics"],
        ),
        entry(
            app("b.Krita", "krita", 5.0, &["Graphics"]),
            vec!["Graphics", "RasterGraphics"],
        ),
        entry(
            app("c.Shotwell", "shotwell", 1.0, &["Graphics"]),
            vec!["Graphics", "Photography"],
        ),
        entry(
            app("d.Firefox", "firefox", 60.0, &["Network", "WebBrowser"]),
            vec!["Network", "WebBrowser"],
        ),
        rich_entry(),
    ];
    Contents {
        built: at_day(20_400),
        apps,
        today: Today {
            day: Some(index(4)),
            week: vec![index(1), index(3)],
            lists: vec![TodayList {
                title: "Paint",
                apps: vec![index(1), index(4)],
            }],
            recent: vec![Recent {
                app: index(4),
                version: "3.0.4",
                date: at_day(20_399),
            }],
        },
        aur: aur_packages(),
        popularity: package_popularity(),
    }
}

fn opened(name: &str, contents: &Contents<'_>) -> Catalog {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.mcat"));
    fs::write(
        &path,
        write(contents).expect("the fixture is a valid catalog"),
    )
    .expect("tmp dir");
    Catalog::open(&path).expect("a written catalog opens")
}

#[test]
fn every_app_reads_back_as_written() {
    let contents = contents();
    let catalog = opened("apps", &contents);
    assert_eq!(catalog.app_count(), contents.apps.len());
    assert_eq!(catalog.built(), contents.built);
    for (position, entry) in contents.apps.iter().enumerate() {
        assert_eq!(catalog.app(index(position)).unwrap(), entry.app);
        assert_eq!(catalog.details(index(position)).unwrap(), entry.details);
        assert_eq!(catalog.search_text(index(position)).unwrap(), entry.search);
    }
}

#[test]
fn apps_are_found_by_id() {
    let catalog = opened("find", &contents());
    assert_eq!(catalog.find_app("org.gimp.GIMP").unwrap(), Some(index(4)));
    assert_eq!(catalog.find_app("a.Darktable").unwrap(), Some(index(0)));
    assert_eq!(catalog.find_app("org.nowhere").unwrap(), None);
}

#[test]
fn categories_list_apps_most_popular_first() {
    let catalog = opened("categories", &contents());
    let graphics = catalog.category(Category::Graphics).unwrap();
    assert_eq!(graphics, vec![index(4), index(1), index(0), index(2)]);
    assert_eq!(
        catalog.category(Category::Internet).unwrap(),
        vec![index(3)]
    );
    assert!(catalog.category(Category::Games).unwrap().is_empty());
}

#[test]
fn chips_need_two_subcategories_of_three_apps() {
    let catalog = opened("chips", &contents());
    let chips = catalog.chips(Category::Graphics).unwrap();
    let names: Vec<&str> = chips.iter().map(|chip| chip.name).collect();
    assert_eq!(names, ["Photography", "Raster graphics"]);
    assert_eq!(chips[1].id, "RasterGraphics");
    assert_eq!(chips[1].apps, vec![index(4), index(1), index(0)]);
    assert!(catalog.chips(Category::Internet).unwrap().is_empty());
}

#[test]
fn today_reads_back_as_written() {
    let contents = contents();
    let catalog = opened("today", &contents);
    assert_eq!(catalog.today().unwrap(), contents.today);
}

#[test]
fn aur_packages_and_popularity_read_back() {
    let contents = contents();
    let catalog = opened("packages", &contents);
    let aur: Vec<AurPackage<'_>> = catalog.aur_packages().map(Result::unwrap).collect();
    assert_eq!(aur, contents.aur);
    assert_eq!(
        catalog.find_aur("localsend-bin").unwrap(),
        Some(contents.aur[1].clone())
    );
    assert_eq!(catalog.find_aur("localsend-git").unwrap(), None);
    assert_eq!(
        catalog.popularity("zlib").unwrap(),
        Some(Popularity::from_percent(99.5))
    );
    assert_eq!(catalog.popularity("glibc").unwrap(), None);
}

#[test]
fn written_file_passes_its_checksum() {
    let file = write(&contents()).unwrap();
    assert!(verify(&file).is_ok());
}

#[test]
fn unsorted_apps_are_refused() {
    let mut contents = contents();
    contents.apps.swap(0, 1);
    assert!(write(&contents).is_err());
}

#[test]
fn today_naming_a_missing_app_is_refused() {
    let mut contents = contents();
    contents.today.day = Some(index(5));
    assert!(write(&contents).is_err());
}

#[test]
fn icon_url_names_the_hash() {
    let icon = IconHash::of_png(b"gimp icon");
    assert_eq!(icon.file_name().len(), 32 + ".png".len());
    assert!(icon.url().ends_with(&icon.file_name()));
    assert_ne!(icon, IconHash::of_png(b"krita icon"));
}
