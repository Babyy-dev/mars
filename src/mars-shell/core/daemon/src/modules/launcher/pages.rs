use std::cmp::Ordering;
use std::collections::HashSet;

use serde_json::json;

use super::act::Act;
use super::calc;
use super::calc::Phrasing;
use super::extras;
use super::lookup;
use super::places::Page;
use super::places::PageKind;
use super::row::Row;
use super::text;
use super::text::Letters;
use super::text::Text;
use super::text::Typos;
use super::text::WORD;
use crate::util::age;

pub(super) const ZEN_DESKTOP_ID: &str = "zen.desktop";
const ZEN: &str = "zen-browser";
const MIN_LETTERS: usize = 3;
const SHOWN: usize = 3;
const ABOVE_WEB_FALLBACK: f64 = 30.0;
const BELOW_WEB_FALLBACK: f64 = 0.9;
const PLACE_STEP: f64 = 0.01;
const TITLE_WEIGHT: f64 = 1.0;
const SITE_WEIGHT: f64 = 0.9;
const ADDRESS_WEIGHT: f64 = 0.8;
const GLYPH_BOOKMARK: &str = "\u{f02e}";
const GLYPH_HISTORY: &str = "\u{f1da}";
const SCHEMES: [&str; 2] = ["https://", "http://"];
const SITE_PREFIX_DROPPED: &str = "www.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Standing {
    NamedBookmark,
    Bookmark,
    History,
}

struct Matched<'page> {
    page: &'page Page,
    title: String,
    site: String,
    standing: Standing,
    quality: f64,
}

#[must_use]
pub(super) fn wanted(text: &str, words: &[String]) -> bool {
    let letters: usize = words.iter().map(|word| word.chars().count()).sum();
    letters >= MIN_LETTERS
        && !extras::prefixed(text)
        && !lookup::prefixed(text)
        && calc::phrasing(text) == Phrasing::Other
}

#[must_use]
pub(super) fn wanted_for(text: &str) -> bool {
    let words: Vec<String> = text::split(&text::lower(text))
        .into_iter()
        .map(String::from)
        .collect();
    wanted(text, &words)
}

#[must_use]
pub(super) fn rows(words: &[String], pages: &[&Page], icon: Option<&str>, now: f64) -> Vec<Row> {
    let mut matched: Vec<Matched> = pages
        .iter()
        .filter_map(|&page| matched(page, words))
        .collect();
    matched.sort_by(|a, b| {
        a.standing
            .cmp(&b.standing)
            .then(b.quality.partial_cmp(&a.quality).unwrap_or(Ordering::Equal))
    });
    let mut shown = HashSet::new();
    matched
        .into_iter()
        .filter(|found| shown.insert((found.site.clone(), found.title.clone())))
        .take(SHOWN)
        .enumerate()
        .map(|(place, found)| {
            let mut row = row(&found, place, now);
            row.icon = icon.map(String::from);
            row
        })
        .collect()
}

fn matched<'page>(page: &'page Page, words: &[String]) -> Option<Matched<'page>> {
    let address = address(&page.url);
    let site = site(address);
    let title = match without_counter(&page.title) {
        "" => address.to_string(),
        title => title.to_string(),
    };
    let title_text = Text::new(&title);
    let site_text = Text::new(site);
    let fields = [
        (title_text, TITLE_WEIGHT),
        (site_text, SITE_WEIGHT),
        (Text::new(address), ADDRESS_WEIGHT),
    ];
    let quality = text::best(words, &fields, Letters::Adjacent, Typos::Refused)?;
    let standing = match page.kind {
        PageKind::Bookmark if names(words, &fields[..2]) => Standing::NamedBookmark,
        PageKind::Bookmark => Standing::Bookmark,
        PageKind::History => Standing::History,
    };
    Some(Matched {
        page,
        title,
        site: site.to_string(),
        standing,
        quality,
    })
}

fn names(words: &[String], fields: &[(Text, f64)]) -> bool {
    words.iter().all(|word| {
        fields.iter().any(|(field, _)| {
            text::text_score(word, field, Letters::Adjacent, Typos::Refused)
                .is_some_and(|score| score >= WORD)
        })
    })
}

fn row(found: &Matched, place: usize, now: f64) -> Row {
    let top = match found.standing {
        Standing::NamedBookmark => ABOVE_WEB_FALLBACK,
        Standing::Bookmark | Standing::History => BELOW_WEB_FALLBACK,
    };
    let score = top - place as f64 * PLACE_STEP;
    let page = found.page;
    let (caption, glyph) = match page.kind {
        PageKind::Bookmark => ("Bookmark", GLYPH_BOOKMARK),
        PageKind::History => ("History", GLYPH_HISTORY),
    };
    let mut row = Row::new(
        found.title.clone(),
        caption,
        score,
        format!("page:{}", page.url),
    );
    row.sub = match (page.kind, page.visited) {
        (PageKind::History, Some(visited)) => {
            let when = format!("visited {}", age::ago(now - visited));
            format!("{} · {when}", found.site)
        }
        _ => found.site.clone(),
    };
    row.glyph = glyph.into();
    row.act = Some(Act::command(
        "spawn.cmd",
        json!({"argv": [ZEN, page.url], "app": true}),
    ));
    row
}

fn without_counter(title: &str) -> &str {
    let title = title.trim();
    title
        .strip_prefix('(')
        .and_then(|rest| rest.split_once(") "))
        .filter(|(count, _)| !count.is_empty() && count.bytes().all(|byte| byte.is_ascii_digit()))
        .map_or(title, |(_, rest)| rest.trim_start())
}

#[must_use]
pub(super) fn address(url: &str) -> &str {
    let without_scheme = SCHEMES
        .iter()
        .find_map(|scheme| url.strip_prefix(scheme))
        .unwrap_or(url);
    without_scheme.strip_suffix('/').unwrap_or(without_scheme)
}

#[must_use]
pub(super) fn site(address: &str) -> &str {
    let host_end = address.find(['/', '?', '#']).unwrap_or(address.len());
    let host = &address[..host_end];
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    host.strip_prefix(SITE_PREFIX_DROPPED).unwrap_or(host)
}
