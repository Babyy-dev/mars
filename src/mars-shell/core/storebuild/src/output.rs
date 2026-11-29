use std::collections::HashMap;
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::SystemTime;

use anyhow::Context;
use flate2::Compression;
use flate2::write::GzEncoder;
use mars_store_catalog::App;
use mars_store_catalog::AppEntry;
use mars_store_catalog::AurPackage as AurRecord;
use mars_store_catalog::CATALOG_URL;
use mars_store_catalog::Categories;
use mars_store_catalog::Contents;
use mars_store_catalog::Details;
use mars_store_catalog::Kind;
use mars_store_catalog::PackagePopularity;
use mars_store_catalog::Popularity;
use mars_store_catalog::Release;
use mars_store_catalog::Screenshot;
use mars_store_catalog::aur_build_of;

use crate::Inputs;
use crate::content::AppContent;
use crate::linking::BrokenLine;
use crate::linking::BrokenReason;
use crate::media::GoneShot;
use crate::today;
use crate::today::Changed;
use crate::today::History;

const BROKEN_REPORT: &str = "broken.txt";

pub(crate) struct Run<'r> {
    pub(crate) inputs: &'r Inputs,
    pub(crate) popularity: &'r HashMap<String, Popularity>,
    pub(crate) now: SystemTime,
    pub(crate) out: &'r Path,
}

pub(crate) fn sort_by_id(apps: &mut Vec<AppContent<'_>>) {
    apps.sort_by(|earlier, later| earlier.id.cmp(&later.id));
    apps.dedup_by(|later, earlier| {
        let repeated = later.id == earlier.id;
        if repeated {
            log::warn!(
                "app {} is linked twice; keeping {}",
                later.id,
                earlier.package
            );
        }
        repeated
    });
}

pub(crate) fn catalog_written(
    run: &Run<'_>,
    apps: &[AppContent<'_>],
    history: &mut History,
) -> anyhow::Result<()> {
    let entries: Vec<AppEntry<'_>> = apps.iter().map(entry_of).collect();
    let changes: Vec<Changed<'_>> = apps
        .iter()
        .map(|app| Changed {
            version: app.version,
            date: app.changed,
        })
        .collect();
    let today = today::today(
        &entries,
        &changes,
        &run.inputs.curated.lists,
        history,
        run.now,
    );
    let app_packages: HashSet<&str> = apps.iter().map(|app| app.package).collect();
    let contents = Contents {
        built: run.now,
        apps: entries,
        today,
        aur: aur_records(run),
        popularity: popularity_rows(run, &app_packages),
    };
    let file = mars_store_catalog::write(&contents).context("writing the catalog")?;
    let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(&file)?;
    let gzipped = encoder.finish()?;
    let name = CATALOG_URL
        .rsplit('/')
        .next()
        .expect("the catalog URL ends in its file name");
    fs::create_dir_all(run.out).with_context(|| format!("creating {}", run.out.display()))?;
    let path = run.out.join(name);
    fs::write(&path, gzipped).with_context(|| format!("writing {}", path.display()))?;
    log::info!(
        "{} apps, {} AUR packages, {} bytes before gzip",
        contents.apps.len(),
        contents.aur.len(),
        file.len()
    );
    Ok(())
}

fn entry_of<'e>(app: &'e AppContent<'_>) -> AppEntry<'e> {
    let rich = !app.description.is_empty() && !app.screenshots.is_empty();
    AppEntry {
        app: App {
            id: &app.id,
            name: app.name,
            summary: app.summary,
            package: app.package,
            icon: app.icon,
            popularity: app.popularity,
            categories: Categories::of(&app.categories),
            source: app.source,
            link: app.link,
            kind: if rich { Kind::Rich } else { Kind::Bare },
            full_page: app.full_page,
            brand: app.brand,
        },
        search: &app.search,
        details: Details {
            description: app.description.clone(),
            developer: app.developer,
            licence: app.licence.as_deref(),
            homepage: app.homepage.as_deref(),
            desktop_id: app.desktop_id,
            flathub_id: app.flathub_id,
            categories: app.categories.clone(),
            screenshots: app
                .screenshots
                .iter()
                .map(|shot| Screenshot {
                    url: shot.url,
                    width: shot.width,
                    height: shot.height,
                    blurhash: &shot.blurhash,
                })
                .collect(),
            releases: app
                .releases
                .iter()
                .map(|release| Release {
                    version: release.version,
                    date: release.date,
                    text: &release.text,
                })
                .collect(),
            variant_fixes: app.variant_fixes.clone(),
        },
    }
}

fn aur_records<'r>(run: &Run<'r>) -> Vec<AurRecord<'r>> {
    let mut records: Vec<AurRecord<'r>> = run
        .inputs
        .aur
        .iter()
        .map(|package| AurRecord {
            name: &package.name,
            summary: &package.description,
            popularity: run
                .popularity
                .get(&package.name)
                .copied()
                .unwrap_or_default(),
            votes: package.votes,
            out_of_date: package.out_of_date,
            build: aur_build_of(&package.name),
        })
        .collect();
    records.sort_by(|earlier, later| earlier.name.cmp(later.name));
    records.dedup_by(|later, earlier| later.name == earlier.name);
    records
}

fn popularity_rows<'r>(run: &Run<'r>, app_packages: &HashSet<&str>) -> Vec<PackagePopularity<'r>> {
    let mut rows: Vec<PackagePopularity<'r>> = run
        .inputs
        .repo
        .iter()
        .filter(|package| !app_packages.contains(package.name.as_str()))
        .filter_map(|package| {
            let popularity = run.popularity.get(&package.name).copied()?;
            (popularity > Popularity::default()).then_some(PackagePopularity {
                name: &package.name,
                popularity,
            })
        })
        .collect();
    rows.sort_by(|earlier, later| earlier.name.cmp(later.name));
    rows.dedup_by(|later, earlier| later.name == earlier.name);
    rows
}

fn reason_words(reason: BrokenReason) -> &'static str {
    match reason {
        BrokenReason::PackageGone => "its package is gone",
        BrokenReason::AppGone => "its app is gone from Flathub and the Arch catalog",
        BrokenReason::PackageLinkedTwice => "another curated line links the same package",
        BrokenReason::PackageOutOfDate => "its package is flagged out of date",
        BrokenReason::AppNotLinked => "its app is not linked to any package",
    }
}

pub(crate) fn report_written(
    run: &Run<'_>,
    linked: &[BrokenLine],
    gone: &[GoneShot],
    apps: &[AppContent<'_>],
) -> anyhow::Result<()> {
    let mut lines = Vec::new();
    for line in linked {
        lines.push(format!(
            "[[{}]] entry {}: {}",
            line.table.key(),
            line.position,
            reason_words(line.reason)
        ));
    }
    for (position, list) in run.inputs.curated.lists.iter().enumerate() {
        for app in &list.apps {
            if apps.binary_search_by(|known| known.id.cmp(app)).is_err() {
                lines.push(format!(
                    "[[list]] entry {position}: {app} is not in the catalog"
                ));
            }
        }
    }
    for shot in gone {
        lines.push(format!("screenshot of {} is gone: {}", shot.app, shot.url));
    }
    let path = run.out.join(BROKEN_REPORT);
    let mut text = lines.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    fs::write(&path, text).with_context(|| format!("writing {}", path.display()))
}
