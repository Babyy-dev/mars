use std::cmp::Ordering;
use std::collections::HashSet;
use std::sync::Arc;

use jiff::tz::TimeZone;
use serde_json::json;

use super::act::Act;
use super::apps::Apps;
use super::calc;
use super::calc::Phrasing;
use super::extras;
use super::lookup;
use super::pages;
use super::places::Page;
use super::projects::Projects;
use super::row::Row;
use super::settings_links;
use super::shortcuts;
use super::shortcuts::Shortcut;
use super::steam::Library;
use super::tabs;
use super::text::lower;
use super::text::split;
use super::things;
use super::things::Thing;
use super::timers;
use super::timers::Pending;
use super::zen_tabs::Tab;
use crate::modules::settings::SettingsIndex;
use crate::util::py;

pub(super) const SHOWN: usize = 8;
const CALCULATOR_APP: &str = "com.marslinux.calculator.desktop";
const OPEN_EXPRESSION: &str = "open-expression";

#[derive(Clone, Copy)]
pub(super) struct Joined<'rows> {
    pub slow: &'rows [Row],
    pub pages: &'rows [Page],
    pub tabs: &'rows [Tab],
}

#[derive(Default)]
struct ZenRows {
    rows: Vec<Row>,
    claimed_windows: HashSet<String>,
}

pub(super) struct Index {
    pub apps: Apps,
    pub games: Library,
    pub projects: Projects,
    pub things: Vec<Thing>,
    pub shortcuts: Vec<Shortcut>,
    pub settings_links: Arc<SettingsIndex>,
    pub pending: Vec<Pending>,
}

#[must_use]
pub(super) fn ranked(
    text: &str,
    index: &Index,
    joined: Joined,
    now: f64,
    tz: &TimeZone,
) -> Vec<Row> {
    let lowered = lower(text);
    let words: Vec<String> = split(&lowered).into_iter().map(String::from).collect();
    let mut found = if lookup::prefixed(text) {
        Vec::new()
    } else if extras::prefixed(text) {
        extras::rows(text, &words, 0)
    } else {
        let mut found = source_rows(text, &words, index, now, tz);
        let zen = if pages::wanted(text, &words) {
            zen_rows(&words, index, joined, now)
        } else {
            ZenRows::default()
        };
        found.retain(|row| !zen.claimed_windows.contains(&row.key));
        let others = found.len() + joined.slow.len();
        found.extend(extras::rows(text, &words, others));
        found.extend(zen.rows);
        found
    };
    found.extend(joined.slow.iter().cloned());
    found.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(Ordering::Equal));
    found
}

fn zen_rows(words: &[String], index: &Index, joined: Joined, now: f64) -> ZenRows {
    let icon = index.apps.icon(pages::ZEN_DESKTOP_ID);
    let tabs = tabs::rows(words, joined.tabs, icon);
    let claimed_windows = tabs
        .fronts
        .iter()
        .flat_map(|tab| {
            index
                .apps
                .window_keys_titled(tab.zen, &tabs::shown_title(tab))
        })
        .collect();
    let open_urls: HashSet<&str> = joined.tabs.iter().map(|tab| tab.url.as_str()).collect();
    let not_open: Vec<&Page> = joined
        .pages
        .iter()
        .filter(|page| !open_urls.contains(page.url.as_str()))
        .collect();
    let mut rows = tabs.rows;
    if index.apps.knows(pages::ZEN_DESKTOP_ID) {
        rows.extend(pages::rows(words, &not_open, icon, now));
    }
    ZenRows {
        rows,
        claimed_windows,
    }
}

fn source_rows(text: &str, words: &[String], index: &Index, now: f64, tz: &TimeZone) -> Vec<Row> {
    let mut found: Vec<Row> = calc::answer(text)
        .map(|answer| calc_row(&answer, text))
        .into_iter()
        .collect();
    found.extend(index.apps.rows(words, now));
    found.retain(|row| {
        !index.games.claimed.contains(&row.key) && !index.projects.claimed.contains(&row.key)
    });
    found.extend(index.games.rows(words, now));
    found.extend(index.projects.rows(words, now));
    let phrasing = calc::phrasing(text);
    if phrasing == Phrasing::Other {
        found.extend(things::matches(&index.things, &things::parse(words)));
    }
    found.extend(timers::rows(text, phrasing, &index.pending, now, tz));
    found.extend(shortcuts::rows(&index.shortcuts, words));
    found.extend(settings_links::rows(&index.settings_links, words));
    found
}

#[must_use]
pub(super) fn calc_row(answer: &calc::Answer, text: &str) -> Row {
    let mut row = Row::new(
        answer.show.clone(),
        "Calculator",
        calc::SCORE,
        "calc".to_string(),
    );
    row.sub = text.trim_matches(py::space).to_string();
    row.glyph = calc::GLYPH.into();
    row.act = Some(Act::copy(&answer.plain));
    row.alt = true;
    row.alt_hint = "open in Calculator".into();
    row.alt_act = Some(Act::command(
        "spawn.app",
        json!({
            "desktop_id": CALCULATOR_APP,
            "action": OPEN_EXPRESSION,
            "parameter": calc::typed_expression(text),
        }),
    ));
    row
}

#[must_use]
pub(super) fn wants_slow(text: &str) -> bool {
    !text.trim_matches(py::space).is_empty()
        && (lookup::prefixed(text) || calc::phrasing(text) == Phrasing::Conversion)
}
