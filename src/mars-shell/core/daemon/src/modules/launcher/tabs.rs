use std::cmp::Ordering;

use serde_json::json;

use super::act::Act;
use super::pages;
use super::row::Row;
use super::text;
use super::text::Letters;
use super::text::Text;
use super::text::Typos;
use super::zen_tabs::FOCUS_TAB;
use super::zen_tabs::Tab;

const SHOWN: usize = 3;
const TAB_WEIGHT: f64 = 0.9;
const TITLE_WEIGHT: f64 = 1.0;
const SITE_WEIGHT: f64 = 0.9;
const ADDRESS_WEIGHT: f64 = 0.8;
const GLYPH_TAB: &str = "\u{f04e9}";

pub(super) struct TabRows<'tab> {
    pub rows: Vec<Row>,
    pub fronts: Vec<&'tab Tab>,
}

struct Matched<'tab> {
    tab: &'tab Tab,
    title: String,
    site: String,
    quality: f64,
}

#[must_use]
pub(super) fn rows<'tab>(words: &[String], tabs: &'tab [Tab], icon: Option<&str>) -> TabRows<'tab> {
    let mut matched: Vec<Matched> = tabs.iter().filter_map(|tab| matched(tab, words)).collect();
    matched.sort_by(|a, b| {
        b.quality
            .partial_cmp(&a.quality)
            .unwrap_or(Ordering::Equal)
            .then(
                b.tab
                    .last_used
                    .partial_cmp(&a.tab.last_used)
                    .unwrap_or(Ordering::Equal),
            )
    });
    matched.truncate(SHOWN);
    let fronts = matched
        .iter()
        .filter(|found| found.tab.selected)
        .map(|found| found.tab)
        .collect();
    let rows = matched
        .iter()
        .map(|found| {
            let mut row = row(found);
            row.icon = icon.map(String::from);
            row
        })
        .collect();
    TabRows { rows, fronts }
}

#[must_use]
pub(super) fn shown_title(tab: &Tab) -> String {
    let title = tab.title.as_deref().unwrap_or("").trim();
    if title.is_empty() {
        pages::address(&tab.url).to_string()
    } else {
        title.to_string()
    }
}

fn matched<'tab>(tab: &'tab Tab, words: &[String]) -> Option<Matched<'tab>> {
    let address = pages::address(&tab.url);
    let site = pages::site(address);
    let title = shown_title(tab);
    let fields = [
        (Text::new(&title), TITLE_WEIGHT),
        (Text::new(site), SITE_WEIGHT),
        (Text::new(address), ADDRESS_WEIGHT),
    ];
    let quality = text::best(words, &fields, Letters::Adjacent, Typos::Refused)?;
    Some(Matched {
        tab,
        title,
        site: site.to_string(),
        quality,
    })
}

fn row(found: &Matched) -> Row {
    let tab = found.tab;
    let mut row = Row::new(
        found.title.clone(),
        "Switch to Tab",
        found.quality * TAB_WEIGHT,
        format!("tab:{}:{}", tab.zen, tab.id),
    );
    row.sub = match tab.space.as_deref().map(str::trim) {
        Some(space) if !space.is_empty() => format!("{} · {space}", found.site),
        _ => found.site.clone(),
    };
    row.glyph = GLYPH_TAB.into();
    row.running = true;
    row.act = Some(Act::command(
        FOCUS_TAB,
        json!({"zen": tab.zen, "tab": tab.id}),
    ));
    row
}
