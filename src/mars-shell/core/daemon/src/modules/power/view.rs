use std::fmt::Write as _;
use std::time::Duration;

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};
use serde_json::{Map, Value, json};

use super::info::{
    self, CRITICAL_AT, FIRMWARE_SWITCHES, GLYPH_PLUGGED, GLYPHS, GLYPHS_CHARGING, Info, Limit,
    SAVER_AT,
};
use super::sys::SwitchState;
use crate::util::py;

const NO_ACCESS: &str = "No write access: run setup.sh to install the udev rule.";

const CPU_LINE_MIN_GAP: Duration = Duration::from_millis(300);
const TREND_BASELINE_DAYS: i64 = 30;
const TREND_MIN_AGE_DAYS: i64 = 7;

#[derive(Clone, Copy, Debug)]
pub(super) struct EnergySample {
    pub microjoules: i64,
    pub at: f64,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct EnergyReading {
    pub sample: EnergySample,
    pub wraps_at: i64,
}

#[must_use]
pub(super) fn battery(info: Option<&Info>, ac: bool, mode_label: &str) -> Value {
    let Some(i) = info else {
        return json!({"present": false});
    };
    let capacity = i.capacity;
    let bar_glyph = if i.charging {
        info::glyph(&GLYPHS_CHARGING, capacity)
    } else if ac {
        GLYPH_PLUGGED
    } else {
        info::glyph(&GLYPHS, capacity)
    };
    let panel_glyph = info::glyph(if ac { &GLYPHS_CHARGING } else { &GLYPHS }, capacity);
    let class = if i.charging {
        "charging"
    } else if ac {
        "plugged"
    } else {
        "discharging"
    };
    let low_on_battery = !ac && capacity <= SAVER_AT;
    let tooltip = if mode_label.is_empty() {
        i.detail.clone()
    } else {
        format!("{}\n{mode_label} mode", i.detail)
    };
    let footer: Vec<String> = [
        i.health.map(|h| format!("Health {h}%")),
        (i.cycles != 0).then(|| format!("{} cycles", i.cycles)),
    ]
    .into_iter()
    .flatten()
    .collect();
    json!({
        "present": true,
        "capacity": capacity,
        "status": i.status,
        "ac": ac,
        "charging": i.charging,
        "draining": i.draining,
        "limit": Value::from(i.limit),
        "detail": i.detail,
        "glyph": bar_glyph,
        "panel_glyph": panel_glyph,
        "class": class,
        "warning": low_on_battery && capacity > CRITICAL_AT,
        "critical": low_on_battery && capacity <= CRITICAL_AT,
        "low": i.status == "Discharging" && capacity <= SAVER_AT,
        "tooltip": tooltip,
        "footer": if footer.is_empty() { "Details".to_string() } else { footer.join(" · ") },
    })
}

#[must_use]
pub(super) fn mode(
    choices: &[String],
    current: &str,
    ac: bool,
    state: &Map<String, Value>,
    writable: bool,
) -> Value {
    let note = if ac {
        format!(
            "{} while plugged in",
            info::mode(info::AC_PROFILE).map_or("", |m| m.label)
        )
    } else if state.get("saver").is_some_and(py::truthy) && current == "low-power" {
        "Battery saver".into()
    } else {
        String::new()
    };
    let profiles: Vec<Value> = choices
        .iter()
        .enumerate()
        .filter_map(|(n, id)| {
            let mode = info::mode(id)?;
            let (label, glyph) = (mode.label, mode.glyph);
            Some(json!({"id": id, "label": label, "glyph": glyph, "tooltip": format!("{label}  ({})", n + 1)}))
        })
        .collect();
    json!({
        "profiles": profiles,
        "current": current,
        "note": note,
        "writable": writable,
        "error": if writable { Value::Null } else { NO_ACCESS.into() },
    })
}

#[must_use]
pub(super) fn limit(supported: bool, limit: Limit, once: bool) -> Value {
    let hint = if once {
        format!("Filling to 100% · back to {limit}% on unplug")
    } else if limit.percent() >= 100.0 {
        "Charges to full".to_string()
    } else {
        format!("Holds at {limit}% while plugged in")
    };
    json!({
        "supported": supported,
        "limit": Value::from(limit),
        "once": once,
        "hint": hint,
        "once_shown": once || limit.percent() < 100.0,
        "min": info::LIMIT_MIN,
        "step": info::LIMIT_STEP,
    })
}

#[must_use]
pub(super) fn firmware(switches: &[SwitchState]) -> Vec<Value> {
    switches
        .iter()
        .filter_map(|state| {
            let switch = FIRMWARE_SWITCHES.iter().find(|s| s.id == state.id)?;
            Some(json!({
                "id": state.id,
                "title": switch.title,
                "sub": switch.subtitle,
                "glyph": switch.glyph,
                "on": state.on,
            }))
        })
        .collect()
}

fn cpu_watts(reading: EnergyReading, last: Option<EnergySample>) -> Option<f64> {
    let last = last?;
    let seconds = reading.sample.at - last.at;
    if seconds <= CPU_LINE_MIN_GAP.as_secs_f64() {
        return None;
    }
    let grown = reading.sample.microjoules - last.microjoules;
    let counter_wrapped = grown < 0;
    let microjoules = if counter_wrapped {
        grown + reading.wraps_at
    } else {
        grown
    };
    Some(microjoules as f64 / 1e6 / seconds)
}

pub(super) fn cpu_line(
    reading: Option<EnergyReading>,
    temp: Option<f64>,
    last: &mut Option<EnergySample>,
) -> String {
    let mut parts = Vec::new();
    if let Some(reading) = reading {
        if let Some(watts) = cpu_watts(reading, *last) {
            parts.push(format!("{watts:.1} W"));
        }
        *last = Some(reading.sample);
    }
    if let Some(t) = temp {
        parts.push(format!("{t:.0} °C"));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("CPU  {}", parts.join(" · "))
    }
}

#[must_use]
pub(super) fn cpu_tooltip(load: f64, temp: Option<f64>) -> String {
    let t = temp
        .filter(|t| *t != 0.0)
        .map_or(String::new(), |t| format!(" · {t:.0} °C"));
    format!("Load {load:.2}{t}\nClick for btop")
}

#[must_use]
pub(super) fn today(now: f64, tz: &TimeZone) -> Date {
    local_date(now, tz).unwrap_or_default()
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "rounded first, and any wall clock in µs fits an i64"
)]
fn local_date(t: f64, tz: &TimeZone) -> Option<Date> {
    let ts = Timestamp::from_microsecond((t * 1e6).round() as i64).ok()?;
    Some(ts.to_zoned(tz.clone()).date())
}

fn days_ago_text(days: i32) -> String {
    match days {
        d if d <= 0 => "today".to_string(),
        1 => "yesterday".to_string(),
        d => format!("{d}d ago"),
    }
}

#[must_use]
pub(super) fn sleep_text(sleep: Option<&Value>, now: f64, tz: &TimeZone) -> Option<String> {
    let s = sleep.filter(|s| py::truthy(s))?;
    let hours = s.get("hours").filter(|h| py::truthy(h))?.as_f64()?;
    let lost = s.get("lost")?.as_f64()?;
    let t = s.get("t")?.as_f64()?;
    let days = (today(now, tz) - local_date(t, tz)?).get_days();
    let lost_text = if lost > 0.0 {
        format!("−{}%", py::g(lost))
    } else {
        "None lost".into()
    };
    let mut text = format!("{lost_text} over {}", info::fmt_hours(hours));
    if let Some(rate) = info::sleep_rate(lost, hours) {
        write!(text, " · {rate:.1}%/h").expect("writing to a String can't fail");
    }
    if s.get("hibernated").is_some_and(py::truthy) {
        text.push_str(" · hibernated");
    } else {
        let deep = s
            .get("deep")
            .map_or(Some(1.0), Value::as_f64)
            .unwrap_or(1.0);
        if deep < info::DEEP_ENOUGH {
            write!(text, " · {} deep", py::pct0(deep)).expect("writing to a String can't fail");
        }
    }
    Some(format!("{text}, {}", days_ago_text(days)))
}

fn entry_day(entry: &Value) -> Option<String> {
    entry.get("d").and_then(Value::as_str).map(String::from)
}

fn trend_baseline<'log>(log: &[&'log Value], month_ago: &str) -> &'log Value {
    let mut baseline: Option<&Value> = None;
    for entry in log {
        let Some(day) = entry_day(entry) else {
            continue;
        };
        let newer_than_baseline =
            baseline.is_none_or(|b| entry_day(b).is_some_and(|baseline_day| day > baseline_day));
        if day.as_str() <= month_ago && newer_than_baseline {
            baseline = Some(entry);
        }
    }
    baseline.unwrap_or(log[0])
}

#[must_use]
pub(super) fn health_trend(log: &[Value], today: Date) -> Option<String> {
    let log: Vec<&Value> = log
        .iter()
        .filter(|e| {
            e.get("full").is_some_and(py::truthy) && e.get("design").is_some_and(py::truthy)
        })
        .collect();
    if log.len() < 2 {
        return None;
    }
    let month_ago = today
        .checked_sub(Span::new().days(TREND_BASELINE_DAYS))
        .ok()?
        .to_string();
    let baseline = trend_baseline(&log, &month_ago);
    let baseline_day: Date = entry_day(baseline)?.parse().ok()?;
    if baseline_day
        > today
            .checked_sub(Span::new().days(TREND_MIN_AGE_DAYS))
            .ok()?
    {
        return None;
    }
    let latest = log[log.len() - 1];
    let share = |e: &Value| e["full"].as_f64().unwrap_or(0.0) / e["design"].as_f64().unwrap_or(1.0);
    let delta = 100.0 * (share(latest) - share(baseline));
    let text = format!("{delta:+.1}% since {}", baseline_day.strftime("%b %-d"));
    Some(text.replacen('-', "−", 1))
}

#[must_use]
pub(super) fn capacity_text(i: &Info, trend: Option<&str>) -> Option<String> {
    if i.full == 0 || i.design == 0 {
        return None;
    }
    let ampere_hours = format!(
        "{:.2} of {:.2} Ah",
        i.full as f64 / 1e6,
        i.design as f64 / 1e6
    );
    match trend.filter(|t| !t.is_empty()) {
        Some(trend) => Some(format!("{ampere_hours} · {trend}")),
        None => Some(ampere_hours),
    }
}
