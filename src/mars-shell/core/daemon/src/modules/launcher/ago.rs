use std::time::Duration;

use jiff::Timestamp;
use jiff::tz::TimeZone;

const JUST_NOW: Duration = Duration::from_mins(2);
const MINUTE: Duration = Duration::from_mins(1);
const HOUR: Duration = Duration::from_hours(1);
const DAY: Duration = Duration::from_hours(24);
const DAYS_SHOWN_AS_AGO: i64 = 7;

#[must_use]
pub(super) fn phrase(verb: &str, at: f64, now: f64, tz: &TimeZone) -> String {
    let seconds = now - at;
    if seconds < JUST_NOW.as_secs_f64() {
        return format!("{verb} just now");
    }
    if seconds < HOUR.as_secs_f64() {
        return format!("{verb} {} min ago", whole(seconds, MINUTE));
    }
    if seconds < DAY.as_secs_f64() {
        return format!("{verb} {} h ago", whole(seconds, HOUR));
    }
    match whole(seconds, DAY) {
        1 => format!("{verb} yesterday"),
        days if days < DAYS_SHOWN_AS_AGO => format!("{verb} {days} days ago"),
        _ => on_day(verb, at, tz),
    }
}

fn whole(seconds: f64, unit: Duration) -> i64 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a floored count of minutes, hours or days since a past moment fits an i64"
    )]
    let count = (seconds / unit.as_secs_f64()).floor() as i64;
    count
}

fn on_day(verb: &str, at: f64, tz: &TimeZone) -> String {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a past moment in microseconds since the epoch fits an i64"
    )]
    let microseconds = (at * 1e6) as i64;
    Timestamp::from_microsecond(microseconds)
        .map(|stamp| {
            let day = stamp.to_zoned(tz.clone()).strftime("%-d %b");
            format!("{verb} on {day}")
        })
        .unwrap_or_default()
}
