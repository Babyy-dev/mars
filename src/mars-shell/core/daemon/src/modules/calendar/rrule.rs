use std::str::FromStr;

use jiff::Span;
use jiff::civil::Date;
use jiff::civil::DateTime;
use jiff::civil::Time;
use thiserror::Error;

use super::ical;

#[derive(Debug, Error)]
pub(super) enum RruleError {
    #[error("bad number {0:?}")]
    BadNumber(String),
    #[error("bad part {0:?}")]
    BadPart(String),
    #[error("bad INTERVAL")]
    BadInterval,
    #[error("bad COUNT")]
    BadCount,
    #[error("bad UNTIL")]
    BadUntil,
    #[error("bad WKST")]
    BadWkst,
    #[error("bad BYDAY {0:?}")]
    BadByday(String),
    #[error("no FREQ")]
    NoFreq,
    #[error("unknown parameter name {0:?}")]
    UnknownParameter(String),
    #[error("not built: {0}")]
    NotBuilt(String),
}

impl RruleError {
    #[must_use]
    pub(super) fn is_not_built(&self) -> bool {
        matches!(self, RruleError::NotBuilt(_))
    }
}

const DATEUTIL_MAX_YEAR: i16 = 9999;
const MAX_PERIODS: usize = 200_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Freq {
    Yearly,
    Monthly,
    Weekly,
    Daily,
}

#[derive(Clone, Debug)]
pub(super) struct Rule {
    pub freq: Freq,
    pub interval: i64,
    pub count: Option<i64>,
    pub wkst: i8,
    pub bymonth: Vec<i8>,
    pub bymonthday: Vec<i8>,
    pub bynmonthday: Vec<i8>,
    pub byyearday: Vec<i16>,
    pub byweekday: Vec<i8>,
    pub bynweekday: Vec<(i8, i32)>,
    pub bysetpos: Vec<i32>,
    pub byhour: Vec<i8>,
    pub byminute: Vec<i8>,
    pub bysecond: Vec<i8>,
}

impl Rule {
    fn empty() -> Rule {
        Rule {
            freq: Freq::Daily,
            interval: 1,
            count: None,
            wkst: 0,
            bymonth: vec![],
            bymonthday: vec![],
            bynmonthday: vec![],
            byyearday: vec![],
            byweekday: vec![],
            bynweekday: vec![],
            bysetpos: vec![],
            byhour: vec![],
            byminute: vec![],
            bysecond: vec![],
        }
    }
}

fn weekday_number(name: &str) -> Option<i8> {
    Some(match name {
        "MO" => 0,
        "TU" => 1,
        "WE" => 2,
        "TH" => 3,
        "FR" => 4,
        "SA" => 5,
        "SU" => 6,
        _ => return None,
    })
}

fn numbers<N: FromStr>(value: &str) -> Result<Vec<N>, RruleError> {
    value
        .split(',')
        .map(|number| {
            number
                .trim()
                .parse::<N>()
                .map_err(|_| RruleError::BadNumber(number.to_string()))
        })
        .collect()
}

#[must_use]
fn weekday(day: Date) -> i8 {
    day.weekday().to_monday_zero_offset()
}

struct Parts {
    rule: Rule,
    freq: Option<Freq>,
    days: Vec<(i8, Option<i32>)>,
    has_weekday: bool,
    has_monthday: bool,
    has_yearday: bool,
}

pub(super) fn parse(text: &str, dtstart: DateTime) -> Result<Rule, RruleError> {
    let text = text.trim();
    let text = text.strip_prefix("RRULE:").unwrap_or(text);
    let mut parts = Parts {
        rule: Rule::empty(),
        freq: None,
        days: Vec::new(),
        has_weekday: false,
        has_monthday: false,
        has_yearday: false,
    };
    for part in text.split(';') {
        let (name, value) = part
            .split_once('=')
            .ok_or_else(|| RruleError::BadPart(part.to_string()))?;
        parts.read(name, value.trim())?;
    }
    parts.into_rule(dtstart)
}

impl Parts {
    fn read(&mut self, name: &str, value: &str) -> Result<(), RruleError> {
        let rule = &mut self.rule;
        match name.trim().to_ascii_uppercase().as_str() {
            "FREQ" => self.freq = Some(freq(value)?),
            "INTERVAL" => {
                rule.interval = value
                    .parse::<i64>()
                    .map_err(|_| RruleError::BadInterval)?
                    .max(1);
            }
            "COUNT" => rule.count = Some(value.parse::<i64>().map_err(|_| RruleError::BadCount)?),
            "UNTIL" => {
                ical::date_or_time(value.trim_end_matches(['Z', 'z']), None)
                    .ok_or(RruleError::BadUntil)?;
            }
            "WKST" => {
                rule.wkst =
                    weekday_number(&value.to_ascii_uppercase()).ok_or(RruleError::BadWkst)?;
            }
            "BYMONTH" => rule.bymonth = numbers(value)?,
            "BYMONTHDAY" => {
                self.has_monthday = true;
                for day in numbers::<i8>(value)? {
                    if day > 0 {
                        rule.bymonthday.push(day);
                    } else if day < 0 {
                        rule.bynmonthday.push(day);
                    }
                }
            }
            "BYYEARDAY" => {
                self.has_yearday = true;
                rule.byyearday = numbers(value)?;
            }
            "BYDAY" => {
                self.has_weekday = true;
                for day in value.split(',') {
                    self.days.push(byday(day)?);
                }
            }
            "BYSETPOS" => rule.bysetpos = numbers(value)?,
            "BYHOUR" => rule.byhour = numbers(value)?,
            "BYMINUTE" => rule.byminute = numbers(value)?,
            "BYSECOND" => rule.bysecond = numbers(value)?,
            "BYWEEKNO" | "BYEASTER" => return Err(RruleError::NotBuilt(name.to_string())),
            other => return Err(RruleError::UnknownParameter(other.to_string())),
        }
        Ok(())
    }

    fn into_rule(self, dtstart: DateTime) -> Result<Rule, RruleError> {
        let mut rule = self.rule;
        rule.freq = self.freq.ok_or(RruleError::NoFreq)?;
        for (weekday, nth) in self.days {
            match nth {
                Some(nth) if rule.freq <= Freq::Monthly => rule.bynweekday.push((weekday, nth)),
                _ => {
                    if !rule.byweekday.contains(&weekday) {
                        rule.byweekday.push(weekday);
                    }
                }
            }
        }
        if !(self.has_monthday || self.has_yearday || self.has_weekday) {
            match rule.freq {
                Freq::Yearly => {
                    if rule.bymonth.is_empty() {
                        rule.bymonth = vec![dtstart.month()];
                    }
                    rule.bymonthday = vec![dtstart.day()];
                }
                Freq::Monthly => rule.bymonthday = vec![dtstart.day()],
                Freq::Weekly => rule.byweekday = vec![weekday(dtstart.date())],
                Freq::Daily => {}
            }
        }
        if rule.byhour.is_empty() {
            rule.byhour = vec![dtstart.hour()];
        }
        if rule.byminute.is_empty() {
            rule.byminute = vec![dtstart.minute()];
        }
        if rule.bysecond.is_empty() {
            rule.bysecond = vec![dtstart.second()];
        }
        Ok(rule)
    }
}

fn freq(value: &str) -> Result<Freq, RruleError> {
    Ok(match value.to_ascii_uppercase().as_str() {
        "YEARLY" => Freq::Yearly,
        "MONTHLY" => Freq::Monthly,
        "WEEKLY" => Freq::Weekly,
        "DAILY" => Freq::Daily,
        other => return Err(RruleError::NotBuilt(format!("FREQ={other}"))),
    })
}

fn byday(text: &str) -> Result<(i8, Option<i32>), RruleError> {
    let text = text.trim().to_ascii_uppercase();
    let (nth, name) = text.split_at(text.len().saturating_sub(2));
    let weekday = weekday_number(name).ok_or_else(|| RruleError::BadByday(text.clone()))?;
    let nth = if nth.is_empty() || nth == "+" {
        None
    } else {
        Some(
            nth.parse::<i32>()
                .map_err(|_| RruleError::BadByday(text.clone()))?,
        )
    };
    Ok((weekday, nth.filter(|nth| *nth != 0)))
}

fn add_days(day: Date, days: i64) -> Option<Date> {
    day.checked_add(Span::new().days(days)).ok()
}

fn days_from(first: Date, count: i16) -> Vec<Date> {
    (0..i64::from(count))
        .filter_map(|offset| add_days(first, offset))
        .collect()
}

fn period(rule: &Rule, cursor: Date) -> Vec<Date> {
    match rule.freq {
        Freq::Yearly => days_from(cursor.first_of_year(), cursor.days_in_year()),
        Freq::Monthly => days_from(cursor.first_of_month(), i16::from(cursor.days_in_month())),
        Freq::Weekly => {
            let mut days = vec![cursor];
            let mut day = cursor;
            for _ in 0..6 {
                let Some(next) = add_days(day, 1) else { break };
                if weekday(next) == rule.wkst {
                    break;
                }
                days.push(next);
                day = next;
            }
            days
        }
        Freq::Daily => vec![cursor],
    }
}

fn nth_weekday_ranges(rule: &Rule, cursor: Date) -> Vec<(Date, Date)> {
    match rule.freq {
        Freq::Yearly if !rule.bymonth.is_empty() => rule
            .bymonth
            .iter()
            .filter_map(|month| Date::new(cursor.year(), *month, 1).ok())
            .map(|first| (first, first.last_of_month()))
            .collect(),
        Freq::Yearly => vec![(cursor.first_of_year(), cursor.last_of_year())],
        Freq::Monthly => vec![(cursor.first_of_month(), cursor.last_of_month())],
        Freq::Weekly | Freq::Daily => vec![],
    }
}

fn nth_weekday(first: Date, last: Date, weekday_wanted: i8, nth: i32) -> Option<Date> {
    let day = if nth < 0 {
        let week = add_days(last, (i64::from(nth) + 1) * 7)?;
        add_days(
            week,
            -i64::from((weekday(week) - weekday_wanted).rem_euclid(7)),
        )
    } else {
        let week = add_days(first, (i64::from(nth) - 1) * 7)?;
        add_days(
            week,
            i64::from((7 - weekday(week) + weekday_wanted).rem_euclid(7)),
        )
    };
    day.filter(|day| *day >= first && *day <= last)
}

fn nth_days(rule: &Rule, cursor: Date) -> Vec<Date> {
    let mut days = Vec::new();
    for (first, last) in nth_weekday_ranges(rule, cursor) {
        for (weekday_wanted, nth) in &rule.bynweekday {
            days.extend(nth_weekday(first, last, *weekday_wanted, *nth));
        }
    }
    days
}

fn keep(rule: &Rule, day: Date, nth: &[Date]) -> bool {
    if !rule.bymonth.is_empty() && !rule.bymonth.contains(&day.month()) {
        return false;
    }
    if !rule.byweekday.is_empty() && !rule.byweekday.contains(&weekday(day)) {
        return false;
    }
    if !rule.bynweekday.is_empty() && !nth.contains(&day) {
        return false;
    }
    if !rule.bymonthday.is_empty() || !rule.bynmonthday.is_empty() {
        let from_end = day.day() - day.days_in_month() - 1;
        if !rule.bymonthday.contains(&day.day()) && !rule.bynmonthday.contains(&from_end) {
            return false;
        }
    }
    if !rule.byyearday.is_empty() {
        let yearday = day.day_of_year();
        let from_end = yearday - day.days_in_year() - 1;
        if !rule.byyearday.contains(&yearday) && !rule.byyearday.contains(&from_end) {
            return false;
        }
    }
    true
}

fn next_cursor(rule: &Rule, cursor: Date) -> Option<Date> {
    match rule.freq {
        Freq::Yearly => {
            let years = i16::try_from(rule.interval).ok()?;
            Date::new(cursor.year().checked_add(years)?, 1, 1).ok()
        }
        Freq::Monthly => cursor
            .first_of_month()
            .checked_add(Span::new().months(rule.interval))
            .ok(),
        Freq::Weekly => {
            let weekday = i64::from(weekday(cursor));
            let wkst = i64::from(rule.wkst);
            let back = if wkst > weekday {
                weekday + 1 + (6 - wkst)
            } else {
                weekday - wkst
            };
            add_days(cursor, -back + rule.interval * 7)
        }
        Freq::Daily => add_days(cursor, rule.interval),
    }
}

fn times_of_day(rule: &Rule) -> Vec<Time> {
    let mut times: Vec<Time> = Vec::new();
    for hour in &rule.byhour {
        for minute in &rule.byminute {
            for second in &rule.bysecond {
                if let Ok(time) = Time::new(*hour, *minute, *second, 0) {
                    times.push(time);
                }
            }
        }
    }
    times.sort();
    times
}

fn set_positions(rule: &Rule, all: &[DateTime]) -> Vec<DateTime> {
    let mut picked: Vec<DateTime> = Vec::new();
    for position in &rule.bysetpos {
        let index = if *position > 0 {
            usize::try_from(*position - 1).ok()
        } else {
            usize::try_from(position.unsigned_abs())
                .ok()
                .and_then(|back| all.len().checked_sub(back))
        };
        if let Some(instant) = index.and_then(|index| all.get(index))
            && !picked.contains(instant)
        {
            picked.push(*instant);
        }
    }
    picked.sort();
    picked
}

fn period_instants(rule: &Rule, cursor: Date, times: &[Time]) -> Vec<DateTime> {
    let nth = if rule.bynweekday.is_empty() {
        Vec::new()
    } else {
        nth_days(rule, cursor)
    };
    let instants: Vec<DateTime> = period(rule, cursor)
        .into_iter()
        .filter(|day| keep(rule, *day, &nth))
        .flat_map(|day| times.iter().map(move |time| day.to_datetime(*time)))
        .collect();
    if rule.bysetpos.is_empty() {
        instants
    } else {
        set_positions(rule, &instants)
    }
}

pub(super) fn expand(
    rule: &Rule,
    dtstart: DateTime,
    before: &dyn Fn(DateTime) -> bool,
    past_until: &dyn Fn(DateTime) -> bool,
) -> Vec<DateTime> {
    let times = times_of_day(rule);
    let mut found = Vec::new();
    let mut count = 0;
    let mut cursor = dtstart.date();
    for _ in 0..MAX_PERIODS {
        for instant in period_instants(rule, cursor, &times) {
            if past_until(instant) {
                return found;
            }
            if instant < dtstart {
                continue;
            }
            if !before(instant) {
                return found;
            }
            found.push(instant);
            count += 1;
            if rule.count.is_some_and(|wanted| count >= wanted) {
                return found;
            }
        }
        match next_cursor(rule, cursor) {
            Some(next) if next.year() < DATEUTIL_MAX_YEAR => cursor = next,
            _ => return found,
        }
    }
    found
}
