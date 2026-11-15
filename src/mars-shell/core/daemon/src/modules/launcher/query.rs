use std::cmp::Ordering;

use jiff::tz::TimeZone;

use super::act::Act;
use super::apps::Apps;
use super::calc;
use super::calc::Phrasing;
use super::extras;
use super::projects::Projects;
use super::row::Row;
use super::shortcuts;
use super::shortcuts::Shortcut;
use super::text::lower;
use super::text::split;
use super::things;
use super::things::Thing;
use super::timers;
use super::timers::Pending;
use crate::util::py;

pub(super) const SHOWN: usize = 8;

pub(super) struct Index {
    pub apps: Apps,
    pub projects: Projects,
    pub things: Vec<Thing>,
    pub shortcuts: Vec<Shortcut>,
    pub pending: Vec<Pending>,
}

#[must_use]
pub(super) fn ranked(text: &str, index: &Index, slow: &[Row], now: f64, tz: &TimeZone) -> Vec<Row> {
    let lowered = lower(text);
    let words: Vec<String> = split(&lowered).into_iter().map(String::from).collect();
    let mut found = if extras::lookup_prefixed(text) {
        Vec::new()
    } else if extras::prefixed(text) {
        extras::rows(text, &words, 0)
    } else {
        let mut found = source_rows(text, &words, index, now, tz);
        let others = found.len() + slow.len();
        found.extend(extras::rows(text, &words, others));
        found
    };
    found.extend(slow.iter().cloned());
    found.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(Ordering::Equal));
    found
}

fn source_rows(text: &str, words: &[String], index: &Index, now: f64, tz: &TimeZone) -> Vec<Row> {
    let mut found: Vec<Row> = calc::answer(text)
        .map(|answer| calc_row(&answer, text))
        .into_iter()
        .collect();
    found.extend(index.apps.rows(words, now));
    found.retain(|row| !index.projects.claimed.contains(&row.key));
    found.extend(index.projects.rows(words, now, tz));
    let phrasing = calc::phrasing(text);
    if phrasing == Phrasing::Other {
        found.extend(things::matches(&index.things, &things::parse(words)));
    }
    found.extend(timers::rows(text, phrasing, &index.pending, now, tz));
    found.extend(shortcuts::rows(&index.shortcuts, words));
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
    row
}

#[must_use]
pub(super) fn wants_slow(text: &str) -> bool {
    !text.trim_matches(py::space).is_empty()
        && (extras::lookup_prefixed(text) || calc::phrasing(text) == Phrasing::Conversion)
}
