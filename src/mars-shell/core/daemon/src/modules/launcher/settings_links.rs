use std::sync::Arc;

use serde_json::json;

use super::act::Act;
use super::asked_source::Asking;
use super::row::Row;
use super::text::Typos;
use crate::hub::Hub;
use crate::modules::settings::SettingsIndex;
use crate::modules::settings::SettingsLink;
use crate::modules::settings::Titles;

const GLYPH: &str = "\u{F0493}";
const WEIGHT: f64 = 0.75;
const ASK: [&str; 2] = ["settings", "setting"];
const CAPTION: &str = "Settings";

pub(super) struct SettingsLinks {
    pub(super) index: Arc<SettingsIndex>,
    pub(super) hub: Hub,
}

#[must_use]
pub(super) fn load(hub: &Hub) -> SettingsLinks {
    SettingsLinks {
        index: SettingsIndex::current().unwrap_or_default(),
        hub: hub.clone(),
    }
}

#[must_use]
pub(super) fn rows(links: &SettingsLinks, words: &[String]) -> Vec<Row> {
    let asking = Asking::read(words, &ASK, &[]);
    if asking.terms.is_empty() || asking.too_short() {
        return vec![];
    }
    let titles = if asking.asked {
        Titles::All
    } else {
        Titles::OneWordByWordsOnly
    };
    let listed = |link: &SettingsLink| link.listed_on(&links.hub);
    let mut found: Vec<Row> = links
        .index
        .matches(&asking.terms, Typos::Refused, titles, listed)
        .iter()
        .filter_map(|found| {
            asking
                .weighed(found.score, WEIGHT)
                .map(|score| row(found.link, score))
        })
        .collect();
    asking.keep_best(&mut found);
    found
}

fn row(link: &SettingsLink, score: f64) -> Row {
    let (title, caption, args) = match link.row() {
        Some(title) => (
            title,
            format!("{CAPTION} › {}", link.page_name),
            json!({"page": link.page, "row": title}),
        ),
        None => (
            link.page_name.as_str(),
            CAPTION.to_string(),
            json!({"page": link.page}),
        ),
    };
    let mut row = Row::new(
        title.to_string(),
        &caption,
        score,
        format!("setting:{}/{title}", link.page),
    );
    row.glyph = GLYPH.into();
    row.act = Some(Act::command("settings.open", args));
    row
}
