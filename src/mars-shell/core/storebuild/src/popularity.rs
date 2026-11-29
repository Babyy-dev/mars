use std::collections::HashMap;

use anyhow::Context;
use mars_store_catalog::Popularity;
use serde::Deserialize;

const PKGSTATS: &str = "https://pkgstats.archlinux.de/api/packages";
const PAGE_SIZE: usize = 10_000;
const MOST_PAGES: usize = 50;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    total: usize,
    package_popularities: Vec<Row>,
}

#[derive(Deserialize)]
struct Row {
    name: String,
    popularity: f64,
}

pub(crate) fn pkgstats() -> anyhow::Result<HashMap<String, Popularity>> {
    let mut popularity = HashMap::new();
    for page in 0..MOST_PAGES {
        let offset = page * PAGE_SIZE;
        let url = format!("{PKGSTATS}?limit={PAGE_SIZE}&offset={offset}");
        let body = crate::fetched(&url)?;
        let read: Page = serde_json::from_slice(&body).with_context(|| format!("reading {url}"))?;
        let rows = read.package_popularities.len();
        for row in read.package_popularities {
            popularity.insert(row.name, Popularity::from_percent(row.popularity));
        }
        if rows == 0 || offset + rows >= read.total {
            return Ok(popularity);
        }
    }
    anyhow::bail!(
        "pkgstats lists more than {} packages",
        MOST_PAGES * PAGE_SIZE
    )
}
