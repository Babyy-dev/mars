use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::OnceLock;

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::civil::DateTime;
use jiff::civil::Time;
use regex::Regex;
use thiserror::Error;

use super::ical;
use super::ical::Component;
use super::ical::Length;
use super::ical::Moment;
use super::ical::TimeDelta;
use super::ical::Tz;
use super::ical::Zones;
use super::rrule;
use super::rrule::RruleError;
use crate::util::py;

const UNSEQUENCED: i64 = -1;

const RULE_PART_ORDER: [&str; 17] = [
    "RSCALE",
    "FREQ",
    "UNTIL",
    "COUNT",
    "INTERVAL",
    "BYSECOND",
    "BYMINUTE",
    "BYHOUR",
    "BYDAY",
    "BYWEEKDAY",
    "BYMONTHDAY",
    "BYYEARDAY",
    "BYWEEKNO",
    "BYMONTH",
    "BYSETPOS",
    "WKST",
    "SKIP",
];

const NUMBER_RULE_PARTS: [&str; 10] = [
    "COUNT",
    "INTERVAL",
    "BYSECOND",
    "BYMINUTE",
    "BYHOUR",
    "BYWEEKNO",
    "BYMONTHDAY",
    "BYYEARDAY",
    "BYSETPOS",
    "BYMONTH",
];

const DATE_LENGTH: usize = "YYYYMMDD".len();
const LOCAL_DATE_TIME_LENGTH: usize = "YYYYMMDDTHHMMSS".len();

fn instant_of(moment: &Moment) -> Option<Timestamp> {
    match moment {
        Moment::Aware(wall, zone) => Some(zone.instant(*wall)),
        Moment::Date(_) | Moment::Floating(_) => None,
    }
}

fn compare(a: &Moment, b: &Moment) -> Ordering {
    match (a, b) {
        (Moment::Aware(wall_a, zone_a), Moment::Aware(wall_b, zone_b)) if zone_a == zone_b => {
            wall_a.cmp(wall_b)
        }
        (Moment::Aware(..), Moment::Aware(..)) => instant_of(a).cmp(&instant_of(b)),
        (Moment::Date(day_a), Moment::Date(day_b)) => day_a.cmp(day_b),
        _ => a.wall().cmp(&b.wall()),
    }
}

fn to_datetime(moment: &Moment, zone: Option<&Tz>) -> Moment {
    let wall = moment.wall();
    match (moment, zone) {
        (Moment::Aware(..), Some(_)) => moment.clone(),
        (Moment::Aware(wall, _), None) => Moment::Floating(*wall),
        (_, Some(zone)) => Moment::Aware(wall, zone.clone()),
        (_, None) => Moment::Floating(wall),
    }
}

fn comparable(moments: &[&Moment]) -> Vec<Moment> {
    if moments.iter().all(|moment| moment.is_date()) {
        return moments.iter().map(|moment| (*moment).clone()).collect();
    }
    let zone = moments.iter().find_map(|moment| moment.tz()).cloned();
    moments
        .iter()
        .map(|moment| to_datetime(moment, zone.as_ref()))
        .collect()
}

fn is_later(a: &Moment, b: &Moment) -> bool {
    let both = comparable(&[a, b]);
    compare(&both[0], &both[1]) == Ordering::Greater
}

fn difference(end: &Moment, start: &Moment) -> TimeDelta {
    let seconds = match (end, start) {
        (Moment::Aware(end_wall, end_zone), Moment::Aware(start_wall, start_zone))
            if end_zone != start_zone =>
        {
            end_zone.instant(*end_wall).as_second() - start_zone.instant(*start_wall).as_second()
        }
        _ => end.wall().duration_since(start.wall()).as_secs(),
    };
    TimeDelta { seconds }
}

fn shifted(moment: &Moment, by: TimeDelta) -> Moment {
    let on_wall = |wall: &DateTime| {
        wall.checked_add(jiff::SignedDuration::from_secs(by.seconds))
            .unwrap_or(*wall)
    };
    match moment {
        Moment::Date(day) => Moment::Date(
            day.checked_add(jiff::Span::new().days(by.days()))
                .unwrap_or(*day),
        ),
        Moment::Floating(wall) => Moment::Floating(on_wall(wall)),
        Moment::Aware(wall, zone) => Moment::Aware(on_wall(wall), zone.clone()),
    }
}

fn shifted_back(moment: &Moment, by: TimeDelta) -> Moment {
    let back = match moment {
        Moment::Date(_) => TimeDelta {
            seconds: -by.days() * ical::SECONDS_PER_DAY,
        },
        Moment::Floating(_) | Moment::Aware(..) => TimeDelta {
            seconds: -by.seconds,
        },
    };
    shifted(moment, back)
}

fn recurrence_ids(moment: &Moment) -> Vec<DateTime> {
    match moment {
        Moment::Date(_) | Moment::Floating(_) => vec![moment.wall()],
        Moment::Aware(wall, zone) => vec![Tz::utc().wall(zone.instant(*wall)), *wall],
    }
}

fn span_contains(span_start: &Moment, span_stop: &Moment, start: &Moment, stop: &Moment) -> bool {
    let all = comparable(&[span_start, span_stop, start, stop]);
    let (span_start, span_stop, start, stop) = (&all[0], &all[1], &all[2], &all[3]);
    if compare(start, stop) == Ordering::Equal {
        if compare(span_start, span_stop) == Ordering::Equal {
            return compare(start, span_start) == Ordering::Equal;
        }
        return compare(span_start, start) != Ordering::Greater
            && compare(start, span_stop) == Ordering::Less;
    }
    if compare(span_start, span_stop) == Ordering::Equal {
        return compare(start, span_start) != Ordering::Greater
            && compare(span_start, stop) == Ordering::Less;
    }
    compare(start, span_stop) == Ordering::Less && compare(span_start, stop) == Ordering::Less
}

pub(super) struct TimeReader {
    pub zones: Zones,
    pub wr_timezone: Option<Tz>,
}

impl TimeReader {
    fn moment(&self, prop: &ical::Prop) -> Option<Moment> {
        ical::date_value(prop, &self.zones).map(|moment| self.in_wr_timezone(moment))
    }

    fn in_wr_timezone(&self, moment: Moment) -> Moment {
        let Some(wr_timezone) = &self.wr_timezone else {
            return moment;
        };
        match moment {
            Moment::Aware(wall, zone) if zone.is_utc() => {
                Moment::Aware(wr_timezone.wall(zone.instant(wall)), wr_timezone.clone())
            }
            Moment::Floating(wall) => Moment::Aware(wall, wr_timezone.clone()),
            other @ (Moment::Date(_) | Moment::Aware(..)) => other,
        }
    }

    fn moments(&self, component: &Component, name: &str) -> Vec<(Moment, Option<Length>)> {
        component
            .all(name)
            .flat_map(|prop| ical::date_values(prop, &self.zones))
            .map(|(moment, length)| {
                let length = length.map(|length| match length {
                    Length::Until(until) => Length::Until(self.in_wr_timezone(until)),
                    span @ Length::Span(_) => span,
                });
                (self.in_wr_timezone(moment), length)
            })
            .collect()
    }
}

pub(super) struct EventAdapter<'calendar> {
    pub component: &'calendar Component,
    pub uid: String,
    start: Moment,
    end: Moment,
    recurrence_id: Option<Moment>,
    recurrence_ids: Vec<DateTime>,
    this_and_future: bool,
    sequence: i64,
}

#[derive(Clone, Copy, Default)]
struct QueryWidening {
    before: TimeDelta,
    after: TimeDelta,
}

impl<'calendar> EventAdapter<'calendar> {
    pub(super) fn new(
        component: &'calendar Component,
        reader: &TimeReader,
        position: usize,
    ) -> Option<EventAdapter<'calendar>> {
        let raw_start = reader.moment(component.get("DTSTART")?)?;
        let raw_end = raw_end(component, reader, &raw_start);
        let mut span = comparable(&[&raw_start, &raw_end]);
        if compare(&span[0], &span[1]) == Ordering::Greater {
            span.swap(0, 1);
        }
        let [start, end]: [Moment; 2] = span
            .try_into()
            .expect("comparable gives back one moment for each it was given");
        let recurrence_id_prop = component.get("RECURRENCE-ID");
        let recurrence_id = recurrence_id_prop.and_then(|prop| reader.moment(prop));
        Some(EventAdapter {
            component,
            uid: component
                .get("UID")
                .map_or_else(|| format!("#{position}"), |prop| prop.value.clone()),
            start,
            end,
            recurrence_ids: recurrence_id
                .as_ref()
                .map(recurrence_ids)
                .unwrap_or_default(),
            this_and_future: recurrence_id_prop.and_then(|prop| prop.param("RANGE"))
                == Some("THISANDFUTURE"),
            recurrence_id,
            sequence: component
                .get("SEQUENCE")
                .and_then(|prop| prop.value.trim().parse().ok())
                .unwrap_or(UNSEQUENCED),
        })
    }

    fn is_modification(&self) -> bool {
        !self.recurrence_ids.is_empty()
    }

    fn duration(&self) -> TimeDelta {
        difference(&self.end, &self.start)
    }

    fn has_recurrence_rules(&self) -> bool {
        self.component.has("RRULE") || self.component.has("RDATE") || self.component.has("EXDATE")
    }

    fn extend_query_span_by(&self) -> QueryWidening {
        let mut widening = QueryWidening {
            before: self.duration(),
            after: TimeDelta::default(),
        };
        if let Some(recurrence_id) = &self.recurrence_id {
            let all = comparable(&[&self.start, &self.end, recurrence_id]);
            match compare(&all[0], &all[2]) {
                Ordering::Less => widening.after = difference(&all[2], &all[0]),
                Ordering::Greater => widening.before = difference(&all[1], &all[2]),
                Ordering::Equal => {}
            }
        }
        widening
    }

    fn move_recurrences_by(&self) -> TimeDelta {
        match (&self.recurrence_id, self.this_and_future) {
            (Some(recurrence_id), true) => {
                let both = comparable(&[&self.start, recurrence_id]);
                difference(&both[0], &both[1])
            }
            _ => TimeDelta::default(),
        }
    }

    fn occurrence(&self) -> Occurrence<'calendar> {
        Occurrence {
            component: self.component,
            start: self.start.clone(),
            end: self.end.clone(),
        }
    }
}

fn raw_end(component: &Component, reader: &TimeReader, raw_start: &Moment) -> Moment {
    if let Some(end) = component.get("DTEND").and_then(|prop| reader.moment(prop)) {
        return end;
    }
    match component
        .get("DURATION")
        .and_then(|prop| ical::duration(&prop.value))
    {
        Some(length) if length.seconds_part() != 0 && raw_start.is_date() => {
            shifted(&to_datetime(raw_start, None), length)
        }
        Some(length) => shifted(raw_start, length),
        None if raw_start.is_date() => shifted(raw_start, TimeDelta::DAY),
        None => raw_start.clone(),
    }
}

struct Rule {
    rule: rrule::Rule,
    until: Option<Moment>,
}

#[derive(Clone, Copy)]
enum StartForm {
    Dates,
    Floating,
    Aware,
}

impl StartForm {
    fn is_aware(self) -> bool {
        matches!(self, StartForm::Aware)
    }
}

fn negative_count() -> &'static Regex {
    static NEGATIVE_COUNT: OnceLock<Regex> = OnceLock::new();
    NEGATIVE_COUNT.get_or_init(|| {
        Regex::new(r"COUNT=-\d+;?").expect("the negative COUNT pattern is a valid regex")
    })
}

fn canonical_rule(raw: &str) -> String {
    let mut parts: BTreeMap<String, String> = BTreeMap::new();
    for pair in raw.trim().split(';') {
        let mut name_and_value = pair.split('=');
        let (Some(name), Some(value), None) = (
            name_and_value.next(),
            name_and_value.next(),
            name_and_value.next(),
        ) else {
            continue;
        };
        let name = name.to_ascii_uppercase();
        let value = if NUMBER_RULE_PARTS.contains(&name.as_str()) {
            value
                .split(',')
                .map(|number| py::int(number).map_or_else(|| number.to_string(), |n| n.to_string()))
                .collect::<Vec<_>>()
                .join(",")
        } else {
            value.to_ascii_uppercase()
        };
        parts.insert(name, value);
    }
    let mut names: Vec<&String> = parts.keys().collect();
    names.sort_by_key(|name| {
        RULE_PART_ORDER
            .iter()
            .position(|known| known == name)
            .unwrap_or(RULE_PART_ORDER.len())
    });
    names
        .iter()
        .map(|name| format!("{name}={}", parts[*name]))
        .collect::<Vec<_>>()
        .join(";")
}

fn until_in(rule_text: &str) -> Option<Moment> {
    let value = rule_text.split(";UNTIL=").nth(1)?.split(';').next()?;
    let value = value.to_ascii_uppercase();
    if value.len() == DATE_LENGTH {
        return ical::date_or_time(&value, None);
    }
    let wall = ical::date_or_time(value.trim_end_matches('Z'), None)?.wall();
    Some(if value.ends_with('Z') {
        Moment::Aware(wall, Tz::utc())
    } else {
        Moment::Floating(wall)
    })
}

#[derive(Debug, Error)]
pub(super) enum SeriesError {
    #[error("RRULE UNTIL values must be specified in UTC when DTSTART is timezone-aware")]
    UntilNotUtc,
    #[error("UNTIL parameter is missing")]
    UntilMissing,
    #[error("UNTIL parameter has a bad format")]
    UntilBadFormat,
    #[error(transparent)]
    Rule(#[from] RruleError),
}

impl SeriesError {
    fn is_not_built(&self) -> bool {
        matches!(self, SeriesError::Rule(error) if error.is_not_built())
    }
}

fn rule_with_start(rule_text: &str, start: DateTime, form: StartForm) -> Result<Rule, SeriesError> {
    let rule_text = negative_count().replace_all(rule_text, "").to_string();
    let until = until_in(&rule_text);
    let mismatch = match &until {
        Some(Moment::Aware(..)) => !form.is_aware(),
        Some(Moment::Floating(_) | Moment::Date(_)) => form.is_aware(),
        None => false,
    };
    if mismatch {
        return Err(SeriesError::UntilNotUtc);
    }
    Ok(Rule {
        rule: rrule::parse(&rule_text, start)?,
        until,
    })
}

fn with_until_repaired(rule_text: &str, form: StartForm) -> Result<String, SeriesError> {
    let Some((before, after)) = rule_text.split_once(";UNTIL=") else {
        return Err(SeriesError::UntilMissing);
    };
    if after.contains(";UNTIL=") {
        return Err(SeriesError::UntilMissing);
    }
    let until_end = after.find(';').unwrap_or(after.len());
    let mut until: Vec<char> = after[..until_end].chars().collect();
    match form {
        StartForm::Dates => until.truncate(DATE_LENGTH),
        StartForm::Floating => {
            until.pop();
        }
        StartForm::Aware => {
            if until.len() == DATE_LENGTH {
                until.extend("T000000".chars());
            }
            if until.len() != LOCAL_DATE_TIME_LENGTH {
                return Err(SeriesError::UntilBadFormat);
            }
            until.push('Z');
        }
    }
    let until: String = until.into_iter().collect();
    Ok(format!("{before}{};UNTIL={until}", &after[until_end..]))
}

fn rules_of(
    component: &Component,
    start: &Moment,
    form: StartForm,
) -> Result<Vec<Rule>, SeriesError> {
    let mut texts: Vec<String> = component
        .all("RRULE")
        .map(|prop| canonical_rule(&prop.value))
        .collect();
    texts.sort();
    texts.dedup();
    let mut rules = Vec::new();
    for text in texts {
        let error = match rule_with_start(&text, start.wall(), form) {
            Ok(rule) => {
                rules.push(rule);
                continue;
            }
            Err(error) => error,
        };
        if error.is_not_built() {
            log::info!("calendar: a repeat this can't expand yet, left out: {error}");
            continue;
        }
        match rule_with_start(&with_until_repaired(&text, form)?, start.wall(), form) {
            Ok(rule) => rules.push(rule),
            Err(error) if error.is_not_built() => {}
            Err(error) => return Err(error),
        }
    }
    Ok(rules)
}

struct RuleSet {
    start: Moment,
    zone: Option<Tz>,
    original_dates: bool,
    excluded_dates: HashSet<Date>,
    excluded_ids: HashSet<DateTime>,
    rdates: Vec<Moment>,
    replaced_lengths: HashMap<DateTime, TimeDelta>,
    rules: Vec<Rule>,
    sequence: i64,
}

impl RuleSet {
    fn new(core: &EventAdapter, reader: &TimeReader) -> Result<RuleSet, SeriesError> {
        let exdates: Vec<Moment> = reader
            .moments(core.component, "EXDATE")
            .into_iter()
            .map(|(moment, _)| moment)
            .collect();
        let mut rdates = Vec::new();
        let mut replaced_lengths = HashMap::new();
        for (rdate, length) in reader.moments(core.component, "RDATE") {
            if let Some(length) = length {
                let length = match length {
                    Length::Span(span) => span,
                    Length::Until(until) => difference(&until, &rdate),
                };
                for id in recurrence_ids(&rdate) {
                    replaced_lengths.insert(id, length);
                }
            }
            rdates.push(rdate);
        }
        let all: Vec<&Moment> = [&core.start, &core.end]
            .into_iter()
            .chain(&exdates)
            .chain(&rdates)
            .collect();
        let zone = all.iter().find_map(|moment| moment.tz()).cloned();
        let start = to_datetime(&core.start, zone.as_ref());
        let form = if all.iter().all(|moment| moment.is_date()) {
            StartForm::Dates
        } else if start.tz().is_some() {
            StartForm::Aware
        } else {
            StartForm::Floating
        };
        let (excluded_dates, excluded_ids) = exclusions(&exdates, zone.as_ref());
        Ok(RuleSet {
            rules: rules_of(core.component, &start, form)?,
            rdates: rdates
                .iter()
                .map(|rdate| to_datetime(rdate, zone.as_ref()))
                .collect(),
            start,
            zone,
            original_dates: core.start.is_date() && core.end.is_date(),
            excluded_dates,
            excluded_ids,
            replaced_lengths,
            sequence: core.sequence,
        })
    }

    fn starts_between(&self, from: &Moment, to: &Moment) -> Vec<Moment> {
        let from = to_datetime(from, self.zone.as_ref());
        let to = to_datetime(to, self.zone.as_ref());
        let mut starts: Vec<Moment> = self
            .set_starts()
            .into_iter()
            .filter(|start| {
                compare(start, &from) != Ordering::Less && compare(start, &to) != Ordering::Greater
            })
            .collect();
        for rule in &self.rules {
            starts.extend(self.rule_starts(rule, &from, &to));
        }
        starts
    }

    fn set_starts(&self) -> Vec<Moment> {
        let last_until = self
            .rules
            .iter()
            .filter_map(|rule| rule.until.as_ref())
            .fold(None::<&Moment>, |last, until| match last {
                Some(last) if !is_later(until, last) => Some(last),
                _ => Some(until),
            });
        let mut starts: Vec<Moment> = self.rdates.clone();
        if last_until.is_none_or(|until| !is_later(&self.start, until)) {
            starts.push(self.start.clone());
        }
        starts.sort_by(compare);
        starts.dedup_by(|a, b| compare(a, b) == Ordering::Equal);
        starts
    }

    fn rule_starts(&self, rule: &Rule, from: &Moment, to: &Moment) -> Vec<Moment> {
        let zone = self.start.tz().cloned();
        let in_zone = |wall: DateTime| match &zone {
            Some(zone) => Moment::Aware(wall, zone.clone()),
            None => Moment::Floating(wall),
        };
        let dateutil_until = rule.until.as_ref().map(|until| match until {
            Moment::Date(_) => Moment::Floating(until.wall()),
            other @ (Moment::Floating(_) | Moment::Aware(..)) => other.clone(),
        });
        let past_until = |wall: DateTime| {
            dateutil_until
                .as_ref()
                .is_some_and(|until| compare(&in_zone(wall), until) == Ordering::Greater)
        };
        let before = |wall: DateTime| compare(&in_zone(wall), to) != Ordering::Greater;
        rrule::expand(&rule.rule, self.start.wall(), &before, &past_until)
            .into_iter()
            .map(in_zone)
            .filter(|start| compare(start, from) != Ordering::Less)
            .filter(|start| {
                rule.until
                    .as_ref()
                    .is_none_or(|until| !is_later(start, until))
            })
            .collect()
    }

    fn original_type(&self, moment: Moment) -> Moment {
        if self.original_dates {
            Moment::Date(moment.wall().date())
        } else {
            moment
        }
    }

    fn excludes_id(&self, ids: &[DateTime]) -> bool {
        ids.iter().any(|id| self.excluded_ids.contains(id))
    }

    fn excludes(&self, start: &Moment, ids: &[DateTime]) -> bool {
        self.excluded_dates.contains(&start.wall().date()) || self.excludes_id(ids)
    }

    fn replaced_length(&self, ids: &[DateTime]) -> Option<TimeDelta> {
        ids.iter().fold(None, |found, id| {
            self.replaced_lengths.get(id).copied().or(found)
        })
    }
}

fn exclusions(exdates: &[Moment], zone: Option<&Tz>) -> (HashSet<Date>, HashSet<DateTime>) {
    let mut dates = HashSet::new();
    let mut ids = HashSet::new();
    for exdate in exdates {
        ids.extend(recurrence_ids(exdate));
        if let Moment::Date(day) = exdate {
            dates.insert(*day);
        }
    }
    for exdate in exdates {
        if let Moment::Floating(wall) = to_datetime(exdate, zone) {
            ids.insert(wall);
        }
    }
    (dates, ids)
}

pub(super) struct Occurrence<'calendar> {
    pub component: &'calendar Component,
    pub start: Moment,
    pub end: Moment,
}

#[derive(Default)]
struct Found<'calendar> {
    occurrences: Vec<Occurrence<'calendar>>,
    starts: Vec<Moment>,
    modifications: HashSet<usize>,
}

pub(super) struct Series<'series, 'calendar> {
    components: &'series [EventAdapter<'calendar>],
    core: Option<usize>,
    modified: HashMap<DateTime, usize>,
    this_and_future: Vec<DateTime>,
    modifications: Vec<usize>,
    rules: Option<RuleSet>,
    widening: QueryWidening,
}

impl<'series, 'calendar> Series<'series, 'calendar> {
    pub(super) fn new(
        components: &'series [EventAdapter<'calendar>],
        reader: &TimeReader,
    ) -> Result<Series<'series, 'calendar>, SeriesError> {
        let mut core: Option<usize> = None;
        let mut modified: HashMap<DateTime, usize> = HashMap::new();
        let mut this_and_future: Vec<DateTime> = Vec::new();
        for (index, adapter) in components.iter().enumerate() {
            if !adapter.is_modification() {
                if core.is_none_or(|current| components[current].sequence < adapter.sequence) {
                    core = Some(index);
                }
                continue;
            }
            for id in &adapter.recurrence_ids {
                let kept = modified
                    .get(id)
                    .is_some_and(|&other| components[other].sequence >= adapter.sequence);
                if !kept {
                    modified.insert(*id, index);
                }
            }
            if adapter.this_and_future {
                this_and_future.push(adapter.recurrence_ids[0]);
            }
        }
        this_and_future.sort();
        let mut modifications: Vec<usize> = modified.values().copied().collect();
        modifications.sort_unstable();
        modifications.dedup();
        let rules = core
            .map(|index| RuleSet::new(&components[index], reader))
            .transpose()?;
        let mut widening = core
            .map(|index| components[index].extend_query_span_by())
            .unwrap_or_default();
        for id in &this_and_future {
            let other = components[modified[id]].extend_query_span_by();
            widening.before = widening.before.max(other.before);
            widening.after = widening.after.max(other.after);
        }
        Ok(Series {
            components,
            core,
            modified,
            this_and_future,
            modifications,
            rules,
            widening,
        })
    }

    pub(super) fn between(&self, from: &Moment, to: &Moment) -> Vec<Occurrence<'calendar>> {
        let mut found = Found::default();
        self.add_rule_occurrences(from, to, &mut found);
        self.add_modifications(from, to, &mut found);
        found.occurrences
    }

    fn add_rule_occurrences(&self, from: &Moment, to: &Moment, found: &mut Found<'calendar>) {
        let (Some(rules), Some(core)) = (&self.rules, self.core) else {
            return;
        };
        let query_from = shifted_back(from, self.widening.before);
        let query_to = shifted(to, self.widening.after);
        for start in rules.starts_between(&query_from, &query_to) {
            let ids = recurrence_ids(&start);
            let returned = found
                .starts
                .iter()
                .any(|other| compare(other, &start) == Ordering::Equal);
            if returned || rules.excludes(&start, &ids) {
                continue;
            }
            let modification = ids
                .iter()
                .fold(None, |found, id| self.modified.get(id).copied().or(found));
            let occurrence = match modification {
                None => {
                    found.starts.push(start.clone());
                    self.occurrence_from_rules(rules, core, &start, &ids)
                }
                Some(index) => {
                    if !found.modifications.insert(index) {
                        continue;
                    }
                    self.components[index].occurrence()
                }
            };
            if span_contains(from, to, &occurrence.start, &occurrence.end) {
                found.occurrences.push(occurrence);
            }
        }
    }

    fn occurrence_from_rules(
        &self,
        rules: &RuleSet,
        core: usize,
        start: &Moment,
        ids: &[DateTime],
    ) -> Occurrence<'calendar> {
        let owner = &self.components[self.owner_of(core, ids[0])];
        let start = shifted(start, owner.move_recurrences_by());
        let length = rules
            .replaced_length(ids)
            .unwrap_or_else(|| owner.duration());
        let end = shifted(&start, length);
        Occurrence {
            component: owner.component,
            start: rules.original_type(start),
            end: rules.original_type(end),
        }
    }

    fn owner_of(&self, core: usize, id: DateTime) -> usize {
        self.this_and_future
            .iter()
            .take_while(|moved_from| **moved_from < id)
            .last()
            .map_or(core, |moved_from| self.modified[moved_from])
    }

    fn add_modifications(&self, from: &Moment, to: &Moment, found: &mut Found<'calendar>) {
        for &index in &self.modifications {
            if found.modifications.contains(&index) {
                continue;
            }
            let adapter = &self.components[index];
            if let Some(rules) = &self.rules
                && self.core_skips(rules, adapter)
            {
                continue;
            }
            if span_contains(from, to, &adapter.start, &adapter.end) {
                found.modifications.insert(index);
                found.occurrences.push(adapter.occurrence());
            }
        }
    }

    fn core_skips(&self, rules: &RuleSet, adapter: &EventAdapter) -> bool {
        if rules.excludes_id(&adapter.recurrence_ids) {
            return true;
        }
        let older_than_core = adapter.has_recurrence_rules()
            && adapter.is_modification()
            && adapter.sequence < rules.sequence;
        older_than_core && !self.rules_reach(rules, adapter)
    }

    fn rules_reach(&self, rules: &RuleSet, adapter: &EventAdapter) -> bool {
        let day = Moment::Floating(
            adapter.recurrence_ids[0]
                .date()
                .to_datetime(Time::midnight()),
        );
        let next_day = shifted(&day, TimeDelta::DAY);
        let query_from = shifted_back(&day, self.widening.before);
        let query_to = shifted(&next_day, self.widening.after);
        rules
            .starts_between(&query_from, &query_to)
            .iter()
            .any(|start| {
                let ids = recurrence_ids(start);
                !rules.excludes(start, &ids)
                    && ids.iter().any(|id| adapter.recurrence_ids.contains(id))
            })
    }
}
