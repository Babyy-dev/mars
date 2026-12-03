use std::fmt;
use std::time::Duration;

use serde_json::{Map, Value};

use super::sys::{self, Sys};
use crate::util::py;

pub(super) struct PowerMode {
    pub profile: &'static str,
    pub label: &'static str,
    pub glyph: &'static str,
    pub osd_icon: &'static str,
    rest_on_battery: &'static str,
    rest_on_charger: &'static str,
    needs_firmware: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PoweredBy {
    Battery,
    Charger,
}

impl PoweredBy {
    #[must_use]
    pub(super) fn from_on_ac(on_ac: bool) -> PoweredBy {
        if on_ac {
            PoweredBy::Charger
        } else {
            PoweredBy::Battery
        }
    }
}

const MODES: [PowerMode; 4] = [
    PowerMode {
        profile: "low-power",
        label: "Low power",
        glyph: "\u{F032A}",
        osd_icon: "power-profile-power-saver-symbolic",
        rest_on_battery: "power",
        rest_on_charger: "power",
        needs_firmware: false,
    },
    PowerMode {
        profile: "quiet",
        label: "Quiet",
        glyph: "\u{F0594}",
        osd_icon: "weather-clear-night-symbolic",
        rest_on_battery: "balance_power",
        rest_on_charger: "balance_power",
        needs_firmware: true,
    },
    PowerMode {
        profile: "balanced",
        label: "Balanced",
        glyph: "\u{F05D1}",
        osd_icon: "power-profile-balanced-symbolic",
        rest_on_battery: "balance_power",
        rest_on_charger: "balance_performance",
        needs_firmware: false,
    },
    PowerMode {
        profile: "performance",
        label: "Performance",
        glyph: "\u{F04C5}",
        osd_icon: "power-profile-performance-symbolic",
        rest_on_battery: "performance",
        rest_on_charger: "performance",
        needs_firmware: false,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SwitchFile {
    GalaxyBookAttribute,
    BatteryChargeTypes,
}

pub(super) const CHARGE_TYPE_STANDARD: &str = "Standard";
const CHARGE_TYPE_LONG_LIFE: &str = "Long_Life";
pub(super) const CHARGE_TYPE_CUSTOM: &str = "Custom";

#[derive(Clone, Copy)]
pub(super) struct ChargeTypes<'a>(pub &'a str);

impl<'a> ChargeTypes<'a> {
    #[must_use]
    pub(super) fn lists(self, charge_type: &str) -> bool {
        self.0
            .split_whitespace()
            .any(|listed| listed.trim_matches(['[', ']']) == charge_type)
    }

    #[must_use]
    pub(super) fn active(self) -> Option<&'a str> {
        self.0
            .split_whitespace()
            .find_map(|listed| listed.strip_prefix('[')?.strip_suffix(']'))
    }
}

impl SwitchFile {
    #[must_use]
    pub(super) fn value(self, on: bool) -> &'static str {
        match (self, on) {
            (SwitchFile::GalaxyBookAttribute, true) => "1",
            (SwitchFile::GalaxyBookAttribute, false) => "0",
            (SwitchFile::BatteryChargeTypes, true) => CHARGE_TYPE_LONG_LIFE,
            (SwitchFile::BatteryChargeTypes, false) => CHARGE_TYPE_STANDARD,
        }
    }

    #[must_use]
    pub(super) fn is_on(self, content: &str) -> bool {
        match self {
            SwitchFile::GalaxyBookAttribute => content == self.value(true),
            SwitchFile::BatteryChargeTypes => {
                ChargeTypes(content).active() == Some(self.value(true))
            }
        }
    }

    #[must_use]
    pub(super) fn can_be_switched(self, content: &str) -> bool {
        match self {
            SwitchFile::GalaxyBookAttribute => true,
            SwitchFile::BatteryChargeTypes => [true, false]
                .iter()
                .all(|on| ChargeTypes(content).lists(self.value(*on))),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct FirmwareSwitch {
    pub id: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub glyph: &'static str,
    pub file: SwitchFile,
}

pub(super) const FIRMWARE_SWITCHES: [FirmwareSwitch; 3] = [
    FirmwareSwitch {
        id: "usb_charging",
        title: "USB charging when off",
        subtitle: "Charge devices from USB while the laptop is off",
        glyph: "\u{F0553}",
        file: SwitchFile::GalaxyBookAttribute,
    },
    FirmwareSwitch {
        id: "power_on_lid_open",
        title: "Power on with lid",
        subtitle: "Boot as soon as the lid is opened",
        glyph: "\u{F0322}",
        file: SwitchFile::GalaxyBookAttribute,
    },
    FirmwareSwitch {
        id: "long_life_charging",
        title: "Limit charging",
        subtitle: "Hold the battery at the level this laptop's maker set",
        glyph: "\u{F1210}",
        file: SwitchFile::BatteryChargeTypes,
    },
];

pub(super) const LIMIT_MIN: i64 = 50;
pub(super) const FULL: i64 = 100;
pub(super) const LIMIT_STEP: i64 = 5;
pub(super) const AC_PROFILE: &str = "performance";
pub(super) const SAMPLE_EVERY: Duration = Duration::from_mins(2);
pub(super) const HISTORY_SPAN: Duration = Duration::from_hours(24);
pub(super) const DEEP_ENOUGH: f64 = 0.9;
const SLEEP_DRAIN_HIGH_PERCENT_PER_HOUR: f64 = 1.5;
const GAUGE_STEP_PERCENT: f64 = 1.0;
const RATE_MIN_LOST_PERCENT: f64 = 3.0 * GAUGE_STEP_PERCENT;
const TYPICAL_DRAIN_MIN_SPAN: Duration = Duration::from_mins(30);
const SAMPLE_GAP_TOLERANCE: f64 = 2.5;
const HELD_MARGIN_PERCENT: f64 = 2.0;
const PICO: f64 = 1e12;

pub(super) const GLYPHS: [&str; 10] = ["󰁺", "󰁻", "󰁼", "󰁽", "󰁾", "󰁿", "󰂀", "󰂁", "󰂂", "󰁹"];
pub(super) const GLYPHS_CHARGING: [&str; 10] = ["󰢜", "󰂆", "󰂇", "󰂈", "󰢝", "󰂉", "󰢞", "󰂊", "󰂋", "󰂅"];
pub(super) const GLYPH_PLUGGED: &str = "\u{F06A5}";

#[must_use]
pub(super) fn mode(profile: &str) -> Option<&'static PowerMode> {
    MODES.iter().find(|m| m.profile == profile)
}

#[must_use]
pub(super) fn resting_preference(profile: &str, powered_by: PoweredBy) -> Option<&'static str> {
    mode(profile).map(|mode| match powered_by {
        PoweredBy::Battery => mode.rest_on_battery,
        PoweredBy::Charger => mode.rest_on_charger,
    })
}

pub(super) fn modes_without_firmware<'a>(
    energy_preferences: &'a [&'a str],
) -> impl Iterator<Item = &'static PowerMode> + 'a {
    MODES.iter().filter(|mode| {
        !mode.needs_firmware
            && energy_preferences.contains(&mode.rest_on_battery)
            && energy_preferences.contains(&mode.rest_on_charger)
    })
}

#[must_use]
pub(super) fn glyph(set: &[&'static str; 10], capacity: i64) -> &'static str {
    let level = py::floordiv(capacity, 10).min(9);
    let index = if level < 0 {
        (10 + level).max(0)
    } else {
        level
    };
    set[usize::try_from(index).expect("a glyph index clamped to 0..=9")]
}

#[must_use]
pub(super) fn sleep_rate(lost: f64, hours: f64) -> Option<f64> {
    (hours > 0.0 && lost >= RATE_MIN_LOST_PERCENT).then(|| lost / hours)
}

#[must_use]
pub(super) fn sleep_drained(lost: f64, hours: f64) -> bool {
    hours > 0.0 && (lost - GAUGE_STEP_PERCENT) / hours > SLEEP_DRAIN_HIGH_PERCENT_PER_HOUR
}

#[must_use]
fn eta_seconds(hours: f64) -> i64 {
    let step_minutes = if hours < 1.0 { 5 } else { 10 };
    let minutes = (step_minutes * py::round(hours * 60.0 / step_minutes as f64)).max(step_minutes);
    minutes * 60
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Limit {
    Int(i64),
    Float(f64),
}

impl Limit {
    #[must_use]
    pub fn percent(self) -> f64 {
        match self {
            Limit::Int(i) => i as f64,
            Limit::Float(f) => f,
        }
    }

    #[must_use]
    pub(super) fn whole(self) -> i64 {
        match self {
            Limit::Int(i) => i,
            Limit::Float(f) => py::round(f),
        }
    }

    fn charge_at(self, full: i64) -> f64 {
        match self {
            Limit::Int(i) => full.saturating_mul(i) as f64 / 100.0,
            Limit::Float(f) => full as f64 * f / 100.0,
        }
    }
}

#[must_use]
pub(super) fn saved_whole_limit(state: &Map<String, Value>) -> Option<i64> {
    let saved = state.get("charge_limit")?;
    saved.as_i64().or_else(|| saved.as_f64().map(py::round))
}

impl From<Limit> for Value {
    fn from(limit: Limit) -> Value {
        match limit {
            Limit::Int(i) => i.into(),
            Limit::Float(f) => f.into(),
        }
    }
}

impl fmt::Display for Limit {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Limit::Int(i) => write!(f, "{i}"),
            Limit::Float(x) => write!(f, "{}", py::stringify(&Value::from(*x))),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChargeFlow {
    DrainingToLimit,
    Charging,
    Discharging,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ReadTime {
    pub mono: f64,
    pub wall: f64,
}

#[derive(Clone, Copy, Debug)]
struct Draw {
    pub flow: Option<ChargeFlow>,
    pub current_microamps: i64,
    pub remaining_microamp_hours: f64,
}

#[derive(Clone, Copy, Debug)]
struct Estimate {
    pub hours: f64,
    pub average_microamps: f64,
}

#[derive(Clone, Copy, Debug)]
struct ShownEstimate {
    hours: f64,
    at: f64,
}

#[derive(Debug, Default)]
pub(super) struct Eta {
    flow: Option<ChargeFlow>,
    average_microamps: Option<f64>,
    averaged_at: f64,
    shown: Option<ShownEstimate>,
}

const ETA_TIME_CONSTANT: Duration = Duration::from_mins(5);
const ETA_KEEP_BELOW: f64 = 0.05;
const ETA_KEEP_ABOVE: f64 = 0.10;

impl Eta {
    fn estimate(
        &mut self,
        draw: Draw,
        t: f64,
        typical_drain: impl FnOnce() -> Option<f64>,
    ) -> Option<Estimate> {
        if draw.flow != self.flow {
            self.flow = draw.flow;
            self.average_microamps = None;
            self.averaged_at = t;
            self.shown = None;
            if draw.flow == Some(ChargeFlow::Discharging) {
                self.average_microamps = typical_drain();
            }
        }
        draw.flow?;
        if draw.current_microamps > 0 {
            self.average_in(draw.current_microamps as f64, t);
        }
        let average_microamps = self.average_microamps.filter(|a| *a != 0.0)?;
        if draw.remaining_microamp_hours <= 0.0 {
            return None;
        }
        let fresh = draw.remaining_microamp_hours / average_microamps;
        let hours = self.kept_estimate(fresh, t).unwrap_or_else(|| {
            self.shown = Some(ShownEstimate {
                hours: fresh,
                at: t,
            });
            fresh
        });
        Some(Estimate {
            hours,
            average_microamps,
        })
    }

    fn average_in(&mut self, current: f64, t: f64) {
        let weight = 1.0 - (-(t - self.averaged_at) / ETA_TIME_CONSTANT.as_secs_f64()).exp();
        self.average_microamps = Some(match self.average_microamps {
            None => current,
            Some(average) => average + (current - average) * weight,
        });
        self.averaged_at = t;
    }

    fn kept_estimate(&self, fresh: f64, t: f64) -> Option<f64> {
        let shown = self.shown?;
        let left = shown.hours - (t - shown.at) / 3600.0;
        let drift = (fresh - left) / left;
        (left > 0.0 && -ETA_KEEP_BELOW < drift && drift < ETA_KEEP_ABOVE).then_some(left)
    }
}

#[must_use]
fn typical_drain(history: &[Value], full: i64) -> Option<f64> {
    let number = |s: &Value, k: &str| s.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let on_ac = |s: &Value| s.get("ac").is_some_and(py::truthy);
    let longest_gap = SAMPLE_GAP_TOLERANCE * SAMPLE_EVERY.as_secs_f64();
    let (mut lost_percent, mut seconds) = (0.0, 0.0);
    for pair in history.windows(2) {
        let (earlier, later) = (&pair[0], &pair[1]);
        let gap = number(later, "t") - number(earlier, "t");
        if !on_ac(earlier) && !on_ac(later) && 0.0 < gap && gap <= longest_gap {
            lost_percent += number(earlier, "c") - number(later, "c");
            seconds += gap;
        }
    }
    if seconds < TYPICAL_DRAIN_MIN_SPAN.as_secs_f64() || lost_percent <= 0.0 || full == 0 {
        return None;
    }
    Some(lost_percent / 100.0 * full as f64 / (seconds / 3600.0))
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Info {
    pub capacity: i64,
    pub status: String,
    pub seconds: Option<i64>,
    pub average_watts: f64,
    pub held: bool,
    pub limit: Limit,
    pub charging: bool,
    pub draining: bool,
    pub watts: f64,
    pub now: i64,
    pub full: i64,
    pub design: i64,
    pub cycles: i64,
    pub health: Option<i64>,
}

impl Info {
    #[cfg(test)]
    pub(super) fn json(&self) -> Value {
        serde_json::json!({
            "capacity": self.capacity, "status": self.status, "limit": Value::from(self.limit),
            "charging": self.charging, "draining": self.draining, "watts": self.watts, "now": self.now,
            "full": self.full, "design": self.design, "cycles": self.cycles, "health": self.health,
        })
    }
}

pub(super) fn battery_info(sys: &Sys, eta: &mut Eta, at: ReadTime) -> Option<Info> {
    let battery = sys.battery()?;
    let attributes = sys::battery_attributes(&battery);
    Some(info_from(sys, &attributes, eta, at))
}

struct Attributes<'map>(&'map Map<String, Value>);

impl Attributes<'_> {
    fn text(&self, key: &str) -> &str {
        self.0.get(key).and_then(Value::as_str).unwrap_or("")
    }

    fn number(&self, key: &str) -> i64 {
        py::int(self.text(key)).unwrap_or(0)
    }
}

fn info_from(sys: &Sys, attributes: &Map<String, Value>, eta: &mut Eta, at: ReadTime) -> Info {
    let read = Attributes(attributes);
    let capacity = read.number("capacity");
    let status = status_now(sys, attributes);
    let (now, full, design) = (
        read.number("charge_now"),
        read.number("charge_full"),
        read.number("charge_full_design"),
    );
    let current = read.number("current_now").saturating_abs();
    let voltage = read.number("voltage_now");
    let limit = limit_now(sys, &read);
    let watts = current.saturating_mul(voltage) as f64 / PICO;
    let draining = status == "Charging" && capacity as f64 > limit.percent();
    let charging = status == "Charging" && !draining;
    let flow = if draining {
        Some(ChargeFlow::DrainingToLimit)
    } else if charging {
        Some(ChargeFlow::Charging)
    } else {
        (status == "Discharging").then_some(ChargeFlow::Discharging)
    };
    let draw = Draw {
        flow,
        current_microamps: current,
        remaining_microamp_hours: remaining_charge(flow, now, limit.charge_at(full)),
    };
    let estimate = eta.estimate(draw, at.mono, || {
        typical_drain(&sys.load_history(HISTORY_SPAN * 2, at.wall), full)
    });
    let held = status == "Not charging" && capacity as f64 >= limit.percent() - HELD_MARGIN_PERCENT;
    Info {
        capacity,
        seconds: estimate.map(|e| eta_seconds(e.hours)),
        average_watts: estimate.map_or(watts, |e| e.average_microamps * voltage as f64 / PICO),
        held,
        status,
        limit,
        charging,
        draining,
        watts,
        now,
        full,
        design,
        cycles: read.number("cycle_count"),
        health: (full != 0 && design != 0)
            .then(|| py::round(full.saturating_mul(100) as f64 / design as f64)),
    }
}

fn limit_now(sys: &Sys, read: &Attributes) -> Limit {
    if !read.0.contains_key("charge_control_end_threshold") {
        return sys.saved_limit(&sys.load_state());
    }
    match read.number("charge_control_end_threshold") {
        0 => Limit::Int(100),
        firmware_limit => Limit::Int(firmware_limit),
    }
}

fn remaining_charge(flow: Option<ChargeFlow>, now: i64, target: f64) -> f64 {
    match flow {
        Some(ChargeFlow::DrainingToLimit) => now as f64 - target,
        Some(ChargeFlow::Charging) => target - now as f64,
        Some(ChargeFlow::Discharging) | None => now as f64,
    }
}

fn status_now(sys: &Sys, attributes: &Map<String, Value>) -> String {
    let status = attributes
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("Unknown");
    let lags_the_adapter = matches!(status, "Charging" | "Not charging" | "Full");
    if lags_the_adapter && !sys.on_ac() {
        return "Discharging".into();
    }
    status.to_string()
}
