use std::fmt;
use std::fmt::Write as _;
use std::str::FromStr;

use serde_json::{Value, json};

use crate::mailbox::CmdError;
use crate::modules::theme::settings_file::{
    Entry, NIGHTLIGHT_FROM, NIGHTLIGHT_SCHEDULE, NIGHTLIGHT_TO, NIGHTLIGHT_WARMTH,
    NightlightSetting,
};

const FILE_HEAD: &str =
    "# Written by mars-core from settings.toml [nightlight] (Settings > Arrangement).\n";
const WARMTH_MIN: &str = "warmth_min";
const WARMTH_MAX: &str = "warmth_max";
const ASKABLE: [&str; 4] = [
    NIGHTLIGHT_SCHEDULE,
    NIGHTLIGHT_FROM,
    NIGHTLIGHT_TO,
    NIGHTLIGHT_WARMTH,
];

type Entries = Vec<(&'static str, Entry)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Schedule {
    Off,
    Sunset,
    Custom,
}

impl Schedule {
    const ALL: [Schedule; 3] = [Schedule::Off, Schedule::Sunset, Schedule::Custom];

    #[must_use]
    pub(super) fn name(self) -> &'static str {
        match self {
            Schedule::Off => "off",
            Schedule::Sunset => "sunset",
            Schedule::Custom => "custom",
        }
    }
}

impl FromStr for Schedule {
    type Err = ();

    fn from_str(text: &str) -> Result<Schedule, ()> {
        Schedule::ALL
            .into_iter()
            .find(|schedule| schedule.name() == text)
            .ok_or(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct WallTime {
    hour: u8,
    minute: u8,
}

impl WallTime {
    const EVENING: WallTime = WallTime {
        hour: 21,
        minute: 0,
    };
    const MORNING: WallTime = WallTime { hour: 7, minute: 0 };
}

impl FromStr for WallTime {
    type Err = ();

    fn from_str(text: &str) -> Result<WallTime, ()> {
        let (hour, minute) = text.split_once(':').ok_or(())?;
        let two_digits = |part: &str| {
            (part.len() == 2 && part.bytes().all(|byte| byte.is_ascii_digit()))
                .then(|| part.parse::<u8>().ok())
                .flatten()
        };
        let (Some(hour), Some(minute)) = (two_digits(hour), two_digits(minute)) else {
            return Err(());
        };
        if hour > 23 || minute > 59 {
            return Err(());
        }
        Ok(WallTime { hour, minute })
    }
}

impl fmt::Display for WallTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.hour, self.minute)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Kelvin(u16);

impl Kelvin {
    const WARMEST: u16 = 2700;
    const COOLEST: u16 = 5000;
    const DEFAULT: Kelvin = Kelvin(3400);

    #[must_use]
    fn of(value: i64) -> Option<Kelvin> {
        u16::try_from(value)
            .ok()
            .filter(|kelvin| (Kelvin::WARMEST..=Kelvin::COOLEST).contains(kelvin))
            .map(Kelvin)
    }

    pub(super) fn asked(value: Option<&Value>) -> Result<Kelvin, CmdError> {
        value
            .and_then(Value::as_i64)
            .and_then(Kelvin::of)
            .ok_or_else(|| {
                CmdError::bad_request(format!(
                    "warmth: whole kelvin, {} to {}",
                    Kelvin::WARMEST,
                    Kelvin::COOLEST
                ))
            })
    }

    #[must_use]
    pub(super) fn get(self) -> u16 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    latitude: f64,
    longitude: f64,
}

impl Place {
    fn of(saved: &NightlightSetting) -> Option<Place> {
        let latitude = saved.latitude.filter(|at| (-90.0..=90.0).contains(at))?;
        let longitude = saved.longitude.filter(|at| (-180.0..=180.0).contains(at))?;
        Some(Place {
            latitude,
            longitude,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct NightSetting {
    pub schedule: Schedule,
    from: WallTime,
    to: WallTime,
    warmth: Kelvin,
    place: Option<Place>,
}

impl Default for NightSetting {
    fn default() -> NightSetting {
        NightSetting::in_effect(&NightlightSetting::default())
    }
}

impl NightSetting {
    #[must_use]
    pub(super) fn in_effect(saved: &NightlightSetting) -> NightSetting {
        let time = |text: Option<&str>, default: WallTime| {
            text.and_then(|text| text.parse().ok()).unwrap_or(default)
        };
        NightSetting {
            schedule: saved
                .schedule
                .as_deref()
                .and_then(|name| name.parse().ok())
                .unwrap_or(Schedule::Custom),
            from: time(saved.from.as_deref(), WallTime::EVENING),
            to: time(saved.to.as_deref(), WallTime::MORNING),
            warmth: saved.warmth.and_then(Kelvin::of).unwrap_or(Kelvin::DEFAULT),
            place: Place::of(saved),
        }
    }

    pub(super) fn changed_by(self, args: &Value) -> Result<(NightSetting, Entries), CmdError> {
        let usage = || {
            CmdError::bad_request(
                "schedule: off, sunset or custom; from, to: HH:MM; warmth: kelvin".into(),
            )
        };
        let asked = args.as_object().ok_or_else(usage)?;
        if asked.is_empty() || asked.keys().any(|key| !ASKABLE.contains(&key.as_str())) {
            return Err(usage());
        }
        let mut changed = self;
        let mut entries = Vec::new();
        if let Some(name) = asked.get(NIGHTLIGHT_SCHEDULE) {
            changed.schedule = name
                .as_str()
                .and_then(|name| name.parse().ok())
                .ok_or_else(|| CmdError::bad_request("schedule: off, sunset or custom".into()))?;
            entries.push((
                NIGHTLIGHT_SCHEDULE,
                Entry::Text(changed.schedule.name().into()),
            ));
        }
        for (key, slot) in [
            (NIGHTLIGHT_FROM, &mut changed.from),
            (NIGHTLIGHT_TO, &mut changed.to),
        ] {
            let Some(time) = asked.get(key) else {
                continue;
            };
            *slot = time
                .as_str()
                .and_then(|text| text.parse().ok())
                .ok_or_else(|| {
                    CmdError::bad_request(format!("{key}: HH:MM, 24-hour, 00:00 to 23:59"))
                })?;
            entries.push((key, Entry::Text(slot.to_string())));
        }
        let window_asked = asked.contains_key(NIGHTLIGHT_FROM)
            || asked.contains_key(NIGHTLIGHT_TO)
            || (asked.contains_key(NIGHTLIGHT_SCHEDULE) && changed.schedule == Schedule::Custom);
        if window_asked && changed.from == changed.to {
            return Err(CmdError::bad_request(
                "from, to: two different times".into(),
            ));
        }
        if asked.contains_key(NIGHTLIGHT_WARMTH) {
            changed.warmth = Kelvin::asked(asked.get(NIGHTLIGHT_WARMTH))?;
            entries.push((
                NIGHTLIGHT_WARMTH,
                Entry::Integer(i64::from(changed.warmth.get())),
            ));
        }
        Ok((changed, entries))
    }

    #[must_use]
    pub(super) fn conf_text(&self) -> String {
        let mut text = String::from(FILE_HEAD);
        writeln!(
            text,
            "schedule={}\nfrom={}\nto={}\nwarmth={}",
            self.schedule.name(),
            self.from,
            self.to,
            self.warmth.get()
        )
        .expect("writing to a String never fails");
        if let Some(place) = self.place {
            writeln!(
                text,
                "latitude={}\nlongitude={}",
                place.latitude, place.longitude
            )
            .expect("writing to a String never fails");
        }
        text
    }

    #[must_use]
    pub(super) fn published(&self) -> Value {
        json!({
            NIGHTLIGHT_SCHEDULE: self.schedule.name(),
            NIGHTLIGHT_FROM: self.from.to_string(),
            NIGHTLIGHT_TO: self.to.to_string(),
            NIGHTLIGHT_WARMTH: self.warmth.get(),
            WARMTH_MIN: Kelvin::WARMEST,
            WARMTH_MAX: Kelvin::COOLEST,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT_FILE: &str =
        "# Written by mars-core from settings.toml [nightlight] (Settings > Arrangement).
schedule=custom
from=21:00
to=07:00
warmth=3400
";

    #[test]
    fn nothing_saved_is_custom_from_nine_to_seven_at_3400() {
        let setting = NightSetting::default();
        assert_eq!(setting.conf_text(), DEFAULT_FILE);
        assert_eq!(
            setting.published(),
            json!({"schedule": "custom", "from": "21:00", "to": "07:00", "warmth": 3400,
                   "warmth_min": 2700, "warmth_max": 5000})
        );
    }

    #[test]
    fn saved_values_that_dont_read_fall_back_one_by_one() {
        let setting = NightSetting::in_effect(&NightlightSetting {
            schedule: Some("sunset".into()),
            from: Some("9pm".into()),
            to: Some("06:30".into()),
            warmth: Some(99_999),
            latitude: Some(59.92),
            longitude: None,
        });
        assert_eq!(
            setting.published(),
            json!({"schedule": "sunset", "from": "21:00", "to": "06:30", "warmth": 3400,
                   "warmth_min": 2700, "warmth_max": 5000})
        );
        assert!(!setting.conf_text().contains("latitude"), "both or neither");
    }

    #[test]
    fn a_saved_place_is_passed_on() {
        let setting = NightSetting::in_effect(&NightlightSetting {
            latitude: Some(19.07),
            longitude: Some(72.88),
            ..NightlightSetting::default()
        });
        assert!(
            setting
                .conf_text()
                .ends_with("warmth=3400\nlatitude=19.07\nlongitude=72.88\n")
        );
    }

    #[test]
    fn only_the_asked_keys_are_written() {
        let (changed, entries) = NightSetting::default()
            .changed_by(&json!({"schedule": "sunset", "warmth": 2700}))
            .unwrap();
        assert_eq!(
            entries,
            [
                (NIGHTLIGHT_SCHEDULE, Entry::Text("sunset".into())),
                (NIGHTLIGHT_WARMTH, Entry::Integer(2700)),
            ]
        );
        assert_eq!(changed.published()["from"], "21:00");
        let (changed, entries) = NightSetting::default()
            .changed_by(&json!({"from": "22:30", "to": "06:05"}))
            .unwrap();
        assert_eq!(
            entries,
            [
                (NIGHTLIGHT_FROM, Entry::Text("22:30".into())),
                (NIGHTLIGHT_TO, Entry::Text("06:05".into())),
            ]
        );
        assert!(changed.conf_text().contains("from=22:30\nto=06:05\n"));
    }

    #[test]
    fn invalid_values_are_refused() {
        for wrong in [
            json!({}),
            json!(null),
            json!({"schedule": "always"}),
            json!({"schedule": 1}),
            json!({"from": "9:00"}),
            json!({"from": "24:00"}),
            json!({"to": "07:60"}),
            json!({"to": "07:00:00"}),
            json!({"to": "+7:00"}),
            json!({"warmth": 2600}),
            json!({"warmth": 5100}),
            json!({"warmth": 3400.5}),
            json!({"warmth": "3400"}),
            json!({"latitude": 19.07}),
            json!({"schedule": "custom", "colour": "red"}),
            json!({"from": "07:00"}),
            json!({"to": "21:00"}),
            json!({"from": "22:00", "to": "22:00"}),
        ] {
            assert_eq!(
                NightSetting::default().changed_by(&wrong).unwrap_err().code,
                "bad_request",
                "{wrong}"
            );
        }
    }

    #[test]
    fn an_empty_custom_window_is_refused_only_when_asked() {
        let empty = NightSetting::in_effect(&NightlightSetting {
            schedule: Some("off".into()),
            from: Some("22:00".into()),
            to: Some("22:00".into()),
            ..NightlightSetting::default()
        });
        assert!(empty.changed_by(&json!({"warmth": 3000})).is_ok());
        assert!(empty.changed_by(&json!({"schedule": "sunset"})).is_ok());
        assert_eq!(
            empty
                .changed_by(&json!({"schedule": "custom"}))
                .unwrap_err()
                .code,
            "bad_request"
        );
        assert!(empty.changed_by(&json!({"to": "06:00"})).is_ok());
    }

    #[test]
    fn wall_times_read_only_as_two_digit_pairs() {
        assert_eq!("00:00".parse(), Ok(WallTime { hour: 0, minute: 0 }));
        assert_eq!(
            "23:59".parse(),
            Ok(WallTime {
                hour: 23,
                minute: 59
            })
        );
        assert_eq!("7:00".parse::<WallTime>(), Err(()));
        assert_eq!("07-00".parse::<WallTime>(), Err(()));
        assert_eq!(WallTime::MORNING.to_string(), "07:00");
    }
}
