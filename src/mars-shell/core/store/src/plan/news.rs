use std::collections::HashSet;
use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::io;
use std::io::Read;
use std::io::Seek;
use std::io::SeekFrom;
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;
use std::time::Instant;
use std::time::SystemTime;

use jiff::Timestamp;
use jiff::fmt::rfc2822::DateTimeParser;
use mars_fetch::http::HttpErr;
use mars_fetch::http::Request;
use quick_xml::Reader;
use quick_xml::events::Event;
use serde_json::Value;
use serde_json::json;
use thiserror::Error;

use crate::pages;

const FEED_URL: &str = "https://archlinux.org/feeds/news/";
const AGENT: &str = "mars-store/1.0";
const FETCH_WITHIN: Duration = Duration::from_secs(10);
const MAX_FEED_BYTES: u64 = 2 * 1024 * 1024;
const FRESH_FOR: Duration = Duration::from_mins(10);
const MANUAL_INTERVENTION: &str = "manual intervention";
const CODE_OPEN: &str = "<code>";
const CODE_CLOSE: &str = "</code>";
const PACKAGE_LINK_OPEN: &str = "href=\"https://archlinux.org/packages/";
const PACKAGE_LINK_CLOSE: &str = "\"";
const PACKAGE_LINK_NAME_SEGMENT: usize = 2;
const READ_IDS_FILE: &str = "mars/store/news-read";
const PACMAN_LOG: &str = "/var/log/pacman.log";
const FULL_UPGRADE_LINE: &str = "[PACMAN] starting full system upgrade";
const PACMAN_LOG_TIME: &str = "%Y-%m-%dT%H:%M:%S%z";
const PACMAN_LOG_TAIL_BYTES: u64 = 1024 * 1024;

static FEED_DATES: DateTimeParser = DateTimeParser::new();

#[derive(Debug, Error)]
pub(super) enum FeedError {
    #[error("fetching Arch news: {0}")]
    Fetch(#[from] HttpErr),
    #[error("reading Arch news: {0}")]
    Xml(#[from] quick_xml::Error),
    #[error("reading the date of Arch news item {title:?}: {source}")]
    Date { title: String, source: jiff::Error },
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct NewsItem {
    link: String,
    title: String,
    date: Timestamp,
    manual: bool,
    named: HashSet<String>,
}

struct Fetched {
    at: Instant,
    items: Vec<NewsItem>,
}

#[derive(Default)]
pub(super) struct ArchNews {
    fetched: Option<Fetched>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Title,
    Link,
    Description,
    Date,
}

#[derive(Default)]
struct OpenItem {
    title: String,
    link: String,
    description: String,
    date: String,
}

impl ArchNews {
    pub(super) fn items(&mut self) -> Result<&[NewsItem], FeedError> {
        let fresh = self
            .fetched
            .as_ref()
            .is_some_and(|fetched| fetched.at.elapsed() < FRESH_FOR);
        let fetched = match self.fetched.take() {
            Some(fetched) if fresh => fetched,
            _ => Fetched {
                items: parsed_feed(&feed()?)?,
                at: Instant::now(),
            },
        };
        Ok(&self.fetched.insert(fetched).items)
    }
}

fn feed() -> Result<Vec<u8>, HttpErr> {
    Request::new(FEED_URL, AGENT)
        .https_only()
        .within(FETCH_WITHIN)
        .up_to(MAX_FEED_BYTES)
        .get()
}

pub(super) fn parsed_feed(xml: &[u8]) -> Result<Vec<NewsItem>, FeedError> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut items = Vec::new();
    let mut open: Option<OpenItem> = None;
    let mut field = None;
    loop {
        buffer.clear();
        match reader.read_event_into(&mut buffer)? {
            Event::Eof => return Ok(items),
            Event::Start(start) if start.name().as_ref() == b"item" => {
                open = Some(OpenItem::default());
            }
            Event::Start(start) => field = Field::of(start.name().as_ref()),
            Event::Text(text) => {
                if let (Some(item), Some(field)) = (open.as_mut(), field) {
                    item.text(field).push_str(&text.unescape()?);
                }
            }
            Event::CData(text) => {
                if let (Some(item), Some(field)) = (open.as_mut(), field) {
                    item.text(field).push_str(&String::from_utf8_lossy(&text));
                }
            }
            Event::End(end) if end.name().as_ref() == b"item" => {
                field = None;
                if let Some(item) = open.take() {
                    items.push(item.finished()?);
                }
            }
            Event::End(_) => field = None,
            _ => {}
        }
    }
}

impl Field {
    fn of(element: &[u8]) -> Option<Field> {
        match element {
            b"title" => Some(Field::Title),
            b"link" => Some(Field::Link),
            b"description" => Some(Field::Description),
            b"pubDate" => Some(Field::Date),
            _ => None,
        }
    }
}

impl OpenItem {
    fn text(&mut self, field: Field) -> &mut String {
        match field {
            Field::Title => &mut self.title,
            Field::Link => &mut self.link,
            Field::Description => &mut self.description,
            Field::Date => &mut self.date,
        }
    }

    fn finished(self) -> Result<NewsItem, FeedError> {
        let date = FEED_DATES
            .parse_timestamp(self.date.trim())
            .map_err(|source| FeedError::Date {
                title: self.title.clone(),
                source,
            })?;
        let manual = [&self.title, &self.description]
            .iter()
            .any(|text| text.to_lowercase().contains(MANUAL_INTERVENTION));
        Ok(NewsItem {
            named: named_packages(&self.title, &self.description),
            link: self.link.trim().to_string(),
            title: self.title.trim().to_string(),
            date,
            manual,
        })
    }
}

fn named_packages(title: &str, description: &str) -> HashSet<String> {
    let mut named: HashSet<String> = title
        .to_lowercase()
        .split(|letter: char| !is_package_name_letter(letter))
        .map(|word| word.trim_end_matches('.'))
        .filter(|word| !word.is_empty())
        .map(String::from)
        .collect();
    let in_code = spans_between(description, CODE_OPEN, CODE_CLOSE).map(str::trim);
    named.extend(in_code.map(String::from));
    let linked = spans_between(description, PACKAGE_LINK_OPEN, PACKAGE_LINK_CLOSE)
        .filter_map(|path| path.split('/').nth(PACKAGE_LINK_NAME_SEGMENT));
    named.extend(linked.map(String::from));
    named
}

fn is_package_name_letter(letter: char) -> bool {
    letter.is_ascii_lowercase() || letter.is_ascii_digit() || "@._+-".contains(letter)
}

fn spans_between<'text>(
    text: &'text str,
    open: &'static str,
    close: &'static str,
) -> impl Iterator<Item = &'text str> {
    text.split(open)
        .skip(1)
        .filter_map(move |after| after.split_once(close).map(|(inside, _)| inside))
}

#[must_use]
pub(super) fn relevant_notes(
    items: &[NewsItem],
    since: Option<Timestamp>,
    is_installed: impl Fn(&str) -> bool,
    read: &HashSet<String>,
) -> Vec<Value> {
    items
        .iter()
        .filter(|item| since.is_none_or(|since| item.date > since))
        .filter(|item| item.named.iter().any(|name| is_installed(name)))
        .map(|item| {
            json!({
                "id": item.link,
                "title": item.title,
                "date": pages::local_date(SystemTime::from(item.date)),
                "link": item.link,
                "manual": item.manual,
                "blocking": item.manual && !read.contains(&item.link),
            })
        })
        .collect()
}

fn read_ids_path() -> PathBuf {
    super::user_folder("XDG_STATE_HOME", ".local/state").join(READ_IDS_FILE)
}

#[must_use]
pub(super) fn read_ids() -> HashSet<String> {
    match fs::read_to_string(read_ids_path()) {
        Ok(text) => text.lines().map(String::from).collect(),
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                log::warn!("reading the Arch news already opened: {error}");
            }
            HashSet::new()
        }
    }
}

pub(crate) fn mark_read(id: &str) -> io::Result<()> {
    if id.is_empty() || id.contains(['\n', '\r']) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a news id is one line",
        ));
    }
    let path = read_ids_path();
    if read_ids().contains(id) {
        return Ok(());
    }
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{id}")
}

#[must_use]
pub(super) fn last_full_upgrade() -> Option<Timestamp> {
    let tail = pacman_log_tail()
        .inspect_err(|error| log::info!("reading {PACMAN_LOG}: {error}"))
        .ok()?;
    last_full_upgrade_in(&tail)
}

fn pacman_log_tail() -> io::Result<String> {
    let mut log = File::open(PACMAN_LOG)?;
    let length = log.metadata()?.len();
    log.seek(SeekFrom::Start(
        length.saturating_sub(PACMAN_LOG_TAIL_BYTES),
    ))?;
    let mut bytes = Vec::new();
    log.read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn last_full_upgrade_in(log: &str) -> Option<Timestamp> {
    let line = log
        .lines()
        .rev()
        .find(|line| line.contains(FULL_UPGRADE_LINE))?;
    let stamp = line.strip_prefix('[')?.split_once(']')?.0;
    jiff::fmt::strtime::parse(PACMAN_LOG_TIME, stamp)
        .and_then(|parsed| parsed.to_timestamp())
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0"><channel><title>Arch Linux: Recent news updates</title>
<link>https://archlinux.org/news/</link>
<item><title>Mkinitcpio &gt;=42 requires manual intervention for TPM2 unlocking</title>
<link>https://archlinux.org/news/mkinitcpio-42/</link>
<description>&lt;p&gt;Run &lt;code&gt;systemd-pcrlock-make-policy.service&lt;/code&gt; first.&lt;/p&gt;</description>
<pubDate>Tue, 22 Sep 2026 09:09:27 +0000</pubDate></item>
<item><title>NVIDIA 590 driver drops Pascal support</title>
<link>https://archlinux.org/news/nvidia-590/</link>
<description>&lt;p&gt;Replace &lt;code&gt;nvidia&lt;/code&gt; with &lt;a href="https://archlinux.org/packages/extra/x86_64/nvidia-open/"&gt;open&lt;/a&gt;.&lt;/p&gt;</description>
<pubDate>Mon, 03 Aug 2026 10:00:00 +0000</pubDate></item>
<item><title>Breaking changes for all users of `varnish`, which is renamed</title>
<link>https://archlinux.org/news/varnish/</link>
<description>&lt;p&gt;Users need manual intervention.&lt;/p&gt;</description>
<pubDate>Wed, 21 Oct 2026 13:52:37 +0000</pubDate></item>
</channel></rss>"#;

    fn items() -> Vec<NewsItem> {
        parsed_feed(FEED.as_bytes()).unwrap()
    }

    fn ids(notes: &[Value]) -> Vec<&str> {
        notes
            .iter()
            .map(|note| note["id"].as_str().unwrap())
            .collect()
    }

    #[test]
    fn items_name_packages_from_the_title_code_and_package_links() {
        let items = items();
        assert_eq!(items.len(), 3);
        assert!(items[0].manual);
        assert!(items[0].named.contains("mkinitcpio"));
        assert!(
            items[0]
                .named
                .contains("systemd-pcrlock-make-policy.service")
        );
        assert!(!items[1].manual);
        assert!(items[1].named.contains("nvidia"));
        assert!(items[1].named.contains("nvidia-open"));
        assert!(items[2].manual);
        assert!(items[2].named.contains("varnish"));
    }

    #[test]
    fn only_news_since_the_last_upgrade_naming_an_installed_package_shows() {
        let installed = ["mkinitcpio", "nvidia-open"];
        let since = "2026-09-01T00:00:00Z".parse().ok();
        let notes = relevant_notes(
            &items(),
            since,
            |name| installed.contains(&name),
            &HashSet::new(),
        );
        assert_eq!(ids(&notes), ["https://archlinux.org/news/mkinitcpio-42/"]);
        let all = relevant_notes(
            &items(),
            None,
            |name| installed.contains(&name),
            &HashSet::new(),
        );
        assert_eq!(all.len(), 2);
    }

    #[test]
    fn unread_manual_intervention_blocks_and_reading_it_unblocks() {
        let installed = |name: &str| name == "varnish" || name == "nvidia";
        let unread = relevant_notes(&items(), None, installed, &HashSet::new());
        let blocking: Vec<bool> = unread
            .iter()
            .map(|note| note["blocking"].as_bool().unwrap())
            .collect();
        assert_eq!(blocking, [false, true]);
        let read = HashSet::from(["https://archlinux.org/news/varnish/".to_string()]);
        let opened = relevant_notes(&items(), None, installed, &read);
        assert!(opened.iter().all(|note| note["blocking"] == false));
        assert_eq!(opened.len(), 2);
    }

    #[test]
    fn the_last_full_upgrade_comes_from_the_newest_upgrade_line() {
        let log = "[2026-11-20T10:00:00+0530] [PACMAN] starting full system upgrade\n\
            [2026-11-26T05:09:09+0530] [PACMAN] starting full system upgrade\n\
            [2026-11-27T08:00:00+0530] [ALPM] installed zip (3.0-14)\n";
        let expected: Timestamp = "2026-11-25T23:39:09Z".parse().unwrap();
        assert_eq!(last_full_upgrade_in(log), Some(expected));
        assert_eq!(last_full_upgrade_in("[ALPM] nothing here\n"), None);
    }
}
