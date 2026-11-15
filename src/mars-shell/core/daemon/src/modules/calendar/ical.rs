use std::cell::RefCell;
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::civil::DateTime;
use jiff::civil::Time;
use jiff::tz::Offset;
use jiff::tz::TimeZone;

pub(super) const SECONDS_PER_DAY: i64 = 86_400;

#[derive(Clone, Debug)]
pub(super) struct Tz {
    pub name: Arc<str>,
    pub tz: TimeZone,
}

impl PartialEq for Tz {
    fn eq(&self, other: &Tz) -> bool {
        self.name == other.name
    }
}

impl Tz {
    #[must_use]
    pub(super) fn utc() -> Tz {
        Tz {
            name: "UTC".into(),
            tz: TimeZone::UTC,
        }
    }

    #[must_use]
    pub(super) fn instant(&self, wall: DateTime) -> Timestamp {
        self.tz
            .to_ambiguous_zoned(wall)
            .compatible()
            .map_or(Timestamp::UNIX_EPOCH, |zoned| zoned.timestamp())
    }

    #[must_use]
    pub(super) fn wall(&self, instant: Timestamp) -> DateTime {
        instant.to_zoned(self.tz.clone()).datetime()
    }

    #[must_use]
    pub(super) fn is_utc(&self) -> bool {
        ["utc", "etc/utc", "z"]
            .iter()
            .any(|name| self.name.eq_ignore_ascii_case(name))
    }
}

#[derive(Clone, Debug)]
pub(super) enum Moment {
    Date(Date),
    Floating(DateTime),
    Aware(DateTime, Tz),
}

impl Moment {
    #[must_use]
    pub(super) fn is_date(&self) -> bool {
        matches!(self, Moment::Date(_))
    }

    #[must_use]
    pub(super) fn wall(&self) -> DateTime {
        match self {
            Moment::Date(day) => day.to_datetime(Time::midnight()),
            Moment::Floating(wall) | Moment::Aware(wall, _) => *wall,
        }
    }

    #[must_use]
    pub(super) fn tz(&self) -> Option<&Tz> {
        match self {
            Moment::Aware(_, zone) => Some(zone),
            Moment::Date(_) | Moment::Floating(_) => None,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Prop {
    pub name: String,
    pub params: Vec<(String, String)>,
    pub value: String,
}

impl Prop {
    #[must_use]
    pub(super) fn param(&self, key: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Component {
    pub name: String,
    pub props: Vec<Prop>,
    pub subs: Vec<Component>,
}

impl Component {
    #[must_use]
    pub(super) fn get(&self, name: &str) -> Option<&Prop> {
        self.props.iter().find(|prop| prop.name == name)
    }

    pub(super) fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Prop> + 'a {
        self.props.iter().filter(move |prop| prop.name == name)
    }

    #[must_use]
    pub(super) fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    pub(super) fn walk<'a>(&'a self, name: &str, found: &mut Vec<&'a Component>) {
        if self.name == name {
            found.push(self);
        }
        for sub in &self.subs {
            sub.walk(name, found);
        }
    }
}

fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = line.strip_prefix([' ', '\t'])
            && let Some(last) = lines.last_mut()
        {
            last.push_str(rest);
            continue;
        }
        if !line.is_empty() {
            lines.push(line.to_string());
        }
    }
    lines
}

fn is_param_end(byte: u8) -> bool {
    matches!(byte, b':' | b';')
}

fn content_line(line: &str) -> Option<Prop> {
    let name_end = line.find([';', ':'])?;
    let name = line[..name_end].to_ascii_uppercase();
    let bytes = line.as_bytes();
    let mut params = Vec::new();
    let mut at = name_end;
    while bytes.get(at) == Some(&b';') {
        at += 1;
        let key_start = at;
        while at < bytes.len() && bytes[at] != b'=' && !is_param_end(bytes[at]) {
            at += 1;
        }
        let key = line[key_start..at].to_ascii_uppercase();
        let mut values = Vec::new();
        if bytes.get(at) == Some(&b'=') {
            at += 1;
            loop {
                if bytes.get(at) == Some(&b'"') {
                    let value_start = at + 1;
                    let close = value_start + line[value_start..].find('"')?;
                    values.push(line[value_start..close].to_string());
                    at = close + 1;
                } else {
                    let value_start = at;
                    while at < bytes.len() && bytes[at] != b',' && !is_param_end(bytes[at]) {
                        at += 1;
                    }
                    values.push(line[value_start..at].to_string());
                }
                if bytes.get(at) != Some(&b',') {
                    break;
                }
                at += 1;
            }
        }
        params.push((key, values.join(",")));
    }
    if bytes.get(at) != Some(&b':') {
        return None;
    }
    Some(Prop {
        name,
        params,
        value: line[at + 1..].to_string(),
    })
}

#[must_use]
pub(super) fn parse(text: &str) -> Option<Component> {
    let mut open: Vec<Component> = Vec::new();
    for line in unfold(text) {
        let Some(prop) = content_line(&line) else {
            continue;
        };
        match prop.name.as_str() {
            "BEGIN" => open.push(Component {
                name: prop.value.trim().to_ascii_uppercase(),
                ..Component::default()
            }),
            "END" => {
                let closed = open.pop()?;
                let Some(parent) = open.last_mut() else {
                    return Some(closed);
                };
                parent.subs.push(closed);
            }
            _ => {
                if let Some(component) = open.last_mut() {
                    component.props.push(prop);
                }
            }
        }
    }
    None
}

#[must_use]
pub(super) fn text(value: &str) -> String {
    let mut unescaped = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(character) = chars.next() {
        if character != '\\' {
            unescaped.push(character);
            continue;
        }
        match chars.peek() {
            Some('n' | 'N') => {
                chars.next();
                unescaped.push('\n');
            }
            Some(&escaped @ (',' | ';' | '\\')) => {
                chars.next();
                unescaped.push(escaped);
            }
            _ => unescaped.push('\\'),
        }
    }
    unescaped
}

pub(super) struct Zones {
    fixed: HashMap<String, Offset>,
    known: RefCell<HashMap<String, Option<Tz>>>,
}

impl Zones {
    #[must_use]
    pub(super) fn of(calendar: &Component) -> Zones {
        let mut fixed = HashMap::new();
        let mut vtimezones = Vec::new();
        calendar.walk("VTIMEZONE", &mut vtimezones);
        for vtimezone in vtimezones {
            let Some(id) = vtimezone.get("TZID") else {
                continue;
            };
            let standard = vtimezone
                .subs
                .iter()
                .find(|sub| sub.name == "STANDARD")
                .or(vtimezone.subs.first());
            if let Some(offset) = standard
                .and_then(|sub| sub.get("TZOFFSETTO"))
                .and_then(|prop| offset(&prop.value))
            {
                fixed.insert(id.value.clone(), offset);
            }
        }
        Zones {
            fixed,
            known: RefCell::default(),
        }
    }

    #[must_use]
    fn get(&self, tzid: &str) -> Option<Tz> {
        if let Some(found) = self.known.borrow().get(tzid) {
            return found.clone();
        }
        let found = zone(tzid).or_else(|| {
            self.fixed.get(tzid).map(|offset| Tz {
                name: tzid.into(),
                tz: TimeZone::fixed(*offset),
            })
        });
        self.known
            .borrow_mut()
            .insert(tzid.to_string(), found.clone());
        found
    }
}

#[must_use]
pub(super) fn zone_exact(name: &str) -> Option<Tz> {
    TimeZone::get(name).ok().map(|tz| Tz {
        name: name.into(),
        tz,
    })
}

#[must_use]
fn zone(tzid: &str) -> Option<Tz> {
    zone_exact(tzid.trim().trim_start_matches('/'))
}

fn offset(value: &str) -> Option<Offset> {
    let value = value.trim();
    let (sign, rest) = match value.as_bytes().first()? {
        b'+' => (1, &value[1..]),
        b'-' => (-1, &value[1..]),
        _ => (1, value),
    };
    if rest.len() < 4 || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let hours: i32 = rest[0..2].parse().ok()?;
    let minutes: i32 = rest[2..4].parse().ok()?;
    let seconds: i32 = if rest.len() >= 6 {
        rest[4..6].parse().ok()?
    } else {
        0
    };
    Offset::from_seconds(sign * (hours * 3600 + minutes * 60 + seconds)).ok()
}

fn digits<N: FromStr>(text: &str) -> Option<N> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn yyyymmdd(text: &str) -> Option<Date> {
    Date::new(
        digits(&text[0..4])?,
        digits(&text[4..6])?,
        digits(&text[6..8])?,
    )
    .ok()
}

#[must_use]
pub(super) fn date_or_time(value: &str, tz: Option<&Tz>) -> Option<Moment> {
    let value = value.trim();
    if value.len() == 8 {
        return Some(Moment::Date(yyyymmdd(value)?));
    }
    let (body, utc) = match value.strip_suffix(['Z', 'z']) {
        Some(body) => (body, true),
        None => (value, false),
    };
    if body.len() < 15 || body.as_bytes()[8] != b'T' {
        return None;
    }
    let wall = yyyymmdd(body)?.at(
        digits(&body[9..11])?,
        digits(&body[11..13])?,
        digits(&body[13..15])?,
        0,
    );
    if utc {
        return Some(Moment::Aware(wall, Tz::utc()));
    }
    Some(match tz {
        Some(zone) => Moment::Aware(wall, zone.clone()),
        None => Moment::Floating(wall),
    })
}

#[must_use]
pub(super) fn date_value(prop: &Prop, zones: &Zones) -> Option<Moment> {
    let tz = prop.param("TZID").and_then(|id| zones.get(id));
    date_or_time(&prop.value, tz.as_ref())
}

#[must_use]
pub(super) fn date_values(prop: &Prop, zones: &Zones) -> Vec<(Moment, Option<Length>)> {
    let tz = prop.param("TZID").and_then(|id| zones.get(id));
    prop.value
        .split(',')
        .filter_map(|value| {
            let value = value.trim();
            let Some((start, end)) = value.split_once('/') else {
                return Some((date_or_time(value, tz.as_ref())?, None));
            };
            let start = date_or_time(start, tz.as_ref())?;
            let length = match duration(end) {
                Some(span) => Length::Span(span),
                None => Length::Until(date_or_time(end, tz.as_ref())?),
            };
            Some((start, Some(length)))
        })
        .collect()
}

#[derive(Clone, Debug)]
pub(super) enum Length {
    Span(TimeDelta),
    Until(Moment),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct TimeDelta {
    pub seconds: i64,
}

impl TimeDelta {
    pub(super) const DAY: TimeDelta = TimeDelta {
        seconds: SECONDS_PER_DAY,
    };

    #[must_use]
    pub(super) fn days(self) -> i64 {
        self.seconds.div_euclid(SECONDS_PER_DAY)
    }

    #[must_use]
    pub(super) fn seconds_part(self) -> i64 {
        self.seconds.rem_euclid(SECONDS_PER_DAY)
    }
}

#[must_use]
pub(super) fn duration(value: &str) -> Option<TimeDelta> {
    let value = value.trim();
    let (negative, rest) = match value.as_bytes().first()? {
        b'-' => (true, &value[1..]),
        b'+' => (false, &value[1..]),
        _ => (false, value),
    };
    let rest = rest.strip_prefix(['P', 'p'])?;
    let mut seconds: i64 = 0;
    let mut number = String::new();
    let mut in_time = false;
    let mut any_unit = false;
    for character in rest.chars() {
        match character.to_ascii_uppercase() {
            '0'..='9' => number.push(character),
            'T' => in_time = true,
            unit @ ('W' | 'D' | 'H' | 'M' | 'S') => {
                let count: i64 = number.parse().ok()?;
                number.clear();
                any_unit = true;
                seconds += count * unit_seconds(unit, in_time)?;
            }
            _ => return None,
        }
    }
    if !any_unit || !number.is_empty() {
        return None;
    }
    Some(TimeDelta {
        seconds: if negative { -seconds } else { seconds },
    })
}

fn unit_seconds(unit: char, in_time: bool) -> Option<i64> {
    Some(match (unit, in_time) {
        ('W', false) => 7 * SECONDS_PER_DAY,
        ('D', false) => SECONDS_PER_DAY,
        ('H', true) => 3600,
        ('M', true) => 60,
        ('S', true) => 1,
        _ => return None,
    })
}
