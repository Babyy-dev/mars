use std::collections::BTreeMap;
use std::collections::HashMap;
use std::sync::OnceLock;

use jiff::Zoned;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use regex::Regex;
use thiserror::Error;

use super::ical;
use super::ical::Component;
use super::ical::Moment;
use super::ical::Zones;
use super::series::EventAdapter;
use super::series::Occurrence;
use super::series::Series;
use super::series::SeriesError;
use super::series::TimeReader;
use crate::util::py;

const BACK_MONTHS: i64 = 2;
const AHEAD_DAYS: i64 = 400;
const MOST_DAYS_IN_A_MONTH: i64 = 31;

const MEETING_LINKS: [&str; 3] = [
    r"https://(?:[\w-]+\.)?zoom\.us/(?:j|my|w|s)/[^\s<>\x22'\\]+",
    r"https://meet\.google\.com/[a-z]{3}-[a-z]{4}-[a-z]{3}",
    r"https://teams\.microsoft\.com/l/meetup-join/[^\s<>\x22'\\]+",
];

const MEETING_LINK_FIELDS: [&str; 4] = ["URL", "X-GOOGLE-CONFERENCE", "LOCATION", "DESCRIPTION"];

#[derive(Clone, Debug)]
pub(super) struct Event {
    pub start: Zoned,
    pub end: Zoned,
    pub all_day: bool,
    pub title: String,
    pub color: String,
    pub link: String,
}

impl Event {
    #[must_use]
    pub(super) fn key(&self) -> String {
        format!(
            "{}|{}",
            python_float_seconds(self.start.timestamp()),
            self.title
        )
    }

    fn last_day(&self) -> Date {
        if self.end <= self.start {
            return self.start.date();
        }
        self.end
            .datetime()
            .checked_sub(jiff::SignedDuration::from_micros(1))
            .map_or(self.end.date(), jiff::civil::DateTime::date)
    }
}

fn python_float_seconds(instant: jiff::Timestamp) -> String {
    if instant.subsec_nanosecond() == 0 {
        format!("{}.0", instant.as_second())
    } else {
        format!("{}", instant.as_microsecond() as f64 / 1e6)
    }
}

fn meeting_pattern() -> &'static Regex {
    static MEETING: OnceLock<Regex> = OnceLock::new();
    MEETING.get_or_init(|| {
        Regex::new(&MEETING_LINKS.join("|")).expect("the meeting link patterns are valid regexes")
    })
}

fn meeting_link(component: &Component) -> String {
    for field in MEETING_LINK_FIELDS {
        let Some(prop) = component.get(field) else {
            continue;
        };
        let value = if field == "URL" {
            prop.value.clone()
        } else {
            ical::text(&prop.value)
        };
        if let Some(found) = meeting_pattern().find(&value) {
            return found
                .as_str()
                .trim_end_matches(['.', ',', ')', ';'])
                .to_string();
        }
    }
    String::new()
}

fn declined_by(component: &Component, me: &str) -> bool {
    component.all("ATTENDEE").any(|attendee| {
        attendee.value.to_lowercase() == me
            && attendee.param("PARTSTAT").unwrap_or("").to_uppercase() == "DECLINED"
    })
}

fn text_of(component: &Component, name: &str) -> String {
    component
        .get(name)
        .map(|prop| ical::text(&prop.value))
        .unwrap_or_default()
}

fn local(moment: &Moment, here: &TimeZone) -> Zoned {
    match moment {
        Moment::Aware(wall, zone) => zone.instant(*wall).to_zoned(here.clone()),
        Moment::Date(_) | Moment::Floating(_) => here
            .to_ambiguous_zoned(moment.wall())
            .compatible()
            .unwrap_or_else(|_| jiff::Timestamp::UNIX_EPOCH.to_zoned(here.clone())),
    }
}

#[derive(Debug, Error)]
enum EventsError {
    #[error("no time zone {0:?}")]
    NoTimeZone(String),
    #[error("an event without a start")]
    EventWithoutStart,
    #[error("not a calendar")]
    NotACalendar,
    #[error(transparent)]
    Series(#[from] SeriesError),
}

fn time_reader(calendar: &Component) -> Result<TimeReader, EventsError> {
    let wr_timezone = match calendar.get("X-WR-TIMEZONE") {
        Some(prop) => Some(
            ical::zone_exact(&ical::text(&prop.value))
                .ok_or_else(|| EventsError::NoTimeZone(prop.value.clone()))?,
        ),
        None => None,
    };
    Ok(TimeReader {
        zones: Zones::of(calendar),
        wr_timezone,
    })
}

fn adapters_by_uid<'calendar>(
    calendar: &'calendar Component,
    reader: &TimeReader,
) -> Result<Vec<Vec<EventAdapter<'calendar>>>, EventsError> {
    let mut vevents = Vec::new();
    calendar.walk("VEVENT", &mut vevents);
    let mut by_uid: Vec<Vec<EventAdapter>> = Vec::new();
    let mut position_of_uid: HashMap<String, usize> = HashMap::new();
    for (position, vevent) in vevents.into_iter().enumerate() {
        let Some(adapter) = EventAdapter::new(vevent, reader, position) else {
            return Err(EventsError::EventWithoutStart);
        };
        if let Some(&index) = position_of_uid.get(&adapter.uid) {
            by_uid[index].push(adapter);
        } else {
            position_of_uid.insert(adapter.uid.clone(), by_uid.len());
            by_uid.push(vec![adapter]);
        }
    }
    Ok(by_uid)
}

struct Owner {
    color: String,
    me: String,
}

impl Owner {
    fn event_of(&self, occurrence: &Occurrence, here: &TimeZone) -> Option<Event> {
        let status = text_of(occurrence.component, "STATUS");
        if status.to_uppercase() == "CANCELLED" || declined_by(occurrence.component, &self.me) {
            return None;
        }
        let summary = text_of(occurrence.component, "SUMMARY");
        let title = py::strip(&summary);
        Some(Event {
            start: local(&occurrence.start, here),
            end: local(&occurrence.end, here),
            all_day: occurrence.start.is_date(),
            title: if title.is_empty() {
                "Untitled".into()
            } else {
                title.to_string()
            },
            color: self.color.clone(),
            link: meeting_link(occurrence.component),
        })
    }
}

fn expand(
    text: &str,
    color: &str,
    from: Date,
    to: Date,
    here: &TimeZone,
) -> Result<Vec<Event>, EventsError> {
    let calendar = ical::parse(text).ok_or(EventsError::NotACalendar)?;
    let reader = time_reader(&calendar)?;
    let owner = Owner {
        color: color.to_string(),
        me: format!(
            "mailto:{}",
            text_of(&calendar, "X-WR-CALNAME").to_lowercase()
        ),
    };
    let (from, to) = (Moment::Date(from), Moment::Date(to));
    let mut events = Vec::new();
    for adapters in adapters_by_uid(&calendar, &reader)? {
        let series = Series::new(&adapters, &reader)?;
        events.extend(
            series
                .between(&from, &to)
                .iter()
                .filter_map(|occurrence| owner.event_of(occurrence, here)),
        );
    }
    Ok(events)
}

#[must_use]
fn window(today: Date) -> (Date, Date) {
    let first = today.first_of_month();
    let back = first
        .checked_sub(jiff::Span::new().days(MOST_DAYS_IN_A_MONTH * BACK_MONTHS))
        .unwrap_or(first)
        .first_of_month();
    (
        back,
        today
            .checked_add(jiff::Span::new().days(AHEAD_DAYS))
            .unwrap_or(today),
    )
}

pub(super) struct CachedCalendar {
    pub text: Option<String>,
    pub color: String,
}

#[must_use]
pub(super) fn gather(
    calendars: &[CachedCalendar],
    today: Date,
    here: &TimeZone,
) -> BTreeMap<Date, Vec<Event>> {
    let (from, to) = window(today);
    let mut days: BTreeMap<Date, Vec<Event>> = BTreeMap::new();
    for calendar in calendars {
        let Some(text) = &calendar.text else {
            continue;
        };
        let events = match expand(text, &calendar.color, from, to, here) {
            Ok(events) => events,
            Err(error) => {
                log::info!("calendar: unreadable: {error}");
                continue;
            }
        };
        for event in events {
            let last = event.last_day();
            let mut day = event.start.date();
            while day <= last {
                days.entry(day).or_default().push(event.clone());
                let Ok(next) = day.tomorrow() else {
                    break;
                };
                day = next;
            }
        }
    }
    for events in days.values_mut() {
        events.sort_by(|a, b| {
            (!a.all_day, a.start.timestamp(), &a.title).cmp(&(
                !b.all_day,
                b.start.timestamp(),
                &b.title,
            ))
        });
    }
    days
}
