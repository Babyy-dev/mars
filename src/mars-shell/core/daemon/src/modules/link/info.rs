use std::collections::HashMap;

use serde_json::{Value, json};
use zbus::zvariant::OwnedValue;

use crate::util::charge;

pub(in crate::modules) type Row = (String, HashMap<String, OwnedValue>);

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Info {
    battery: Option<u32>,
    charging: Option<bool>,
    full_in: Option<i32>,
    storage_free: Option<u64>,
    storage_total: Option<u64>,
    model: Option<String>,
    android: Option<String>,
    temperature: Option<f64>,
    playing: Option<NowPlaying>,
    last_linked: Option<u64>,
    unable: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct NowPlaying {
    title: String,
    artist: String,
    playing: bool,
}

impl Info {
    pub(super) fn from_fields(fields: &HashMap<String, OwnedValue>) -> Info {
        let text = |name: &str| {
            fields
                .get(name)
                .and_then(|value| value.downcast_ref::<&str>().ok())
                .map(String::from)
        };
        let playing = text("title")
            .filter(|title| !title.is_empty())
            .map(|title| NowPlaying {
                title,
                artist: text("artist").unwrap_or_default(),
                playing: fields
                    .get("playing")
                    .and_then(|value| value.downcast_ref::<bool>().ok())
                    .unwrap_or_default(),
            });
        Info {
            battery: fields.get("battery").and_then(|v| v.downcast_ref().ok()),
            charging: fields.get("charging").and_then(|v| v.downcast_ref().ok()),
            full_in: fields.get("fullIn").and_then(|v| v.downcast_ref().ok()),
            storage_free: fields
                .get("storageFree")
                .and_then(|v| v.downcast_ref().ok()),
            storage_total: fields
                .get("storageTotal")
                .and_then(|v| v.downcast_ref().ok()),
            model: text("model"),
            android: text("android"),
            temperature: fields
                .get("temperature")
                .and_then(|v| v.downcast_ref().ok()),
            playing,
            last_linked: fields.get("lastLinked").and_then(|v| v.downcast_ref().ok()),
            unable: fields
                .get("unable")
                .and_then(|v| v.try_clone().ok())
                .and_then(|v| Vec::<String>::try_from(v).ok())
                .unwrap_or_default(),
        }
    }

    #[must_use]
    pub(super) fn last_linked(&self) -> Option<u64> {
        self.last_linked
    }

    #[must_use]
    pub(super) fn has_battery(&self) -> bool {
        self.battery.is_some()
    }

    #[must_use]
    pub(super) fn app_cannot(&self, control: &str) -> bool {
        self.unable.iter().any(|unable| unable == control)
    }

    pub(super) fn fill(&self, shown: &mut Value, warn_at: i64) {
        let seconds = self.full_in.filter(|m| *m >= 0).map(|m| i64::from(m) * 60);
        let level = self.battery.map(i64::from);
        let charging = self.charging.unwrap_or_default();
        for (key, value) in charge::shown(level, charging, seconds, warn_at)
            .as_object()
            .into_iter()
            .flatten()
        {
            shown[key] = value.clone();
        }
        shown["storage_free"] = json!(self.storage_free);
        shown["storage_total"] = json!(self.storage_total);
        shown["model"] = json!(self.model.as_deref().unwrap_or_default());
        shown["android"] = json!(self.android.as_deref().unwrap_or_default());
        let temperature = self
            .temperature
            .map(|celsius| (celsius * 10.0).round() / 10.0);
        shown["temperature"] = json!(temperature);
        shown["hot"] = json!(temperature.is_some_and(charge::is_hot));
        shown["playing"] = self.playing.as_ref().map_or(Value::Null, |playing| {
            json!({"title": playing.title, "artist": playing.artist, "playing": playing.playing})
        });
    }
}

pub(super) fn by_key(rows: Vec<Row>) -> HashMap<String, Info> {
    rows.into_iter()
        .map(|(key, fields)| (key, Info::from_fields(&fields)))
        .collect()
}

#[cfg(test)]
mod tests {
    use zbus::zvariant::{Str, Value as DbusValue};

    use super::*;
    use crate::util::charge::Levels;

    const WARN_AT: i64 = 20;

    fn owned(value: DbusValue<'_>) -> OwnedValue {
        OwnedValue::try_from(value).unwrap()
    }

    #[test]
    fn told_fields_are_shown_and_untold_ones_are_null() {
        let fields = HashMap::from([
            ("battery".to_string(), owned(DbusValue::U32(81))),
            ("charging".to_string(), owned(DbusValue::Bool(true))),
            ("fullIn".to_string(), owned(DbusValue::I32(42))),
            (
                "storageFree".to_string(),
                owned(DbusValue::U64(82_000_000_000)),
            ),
            (
                "model".to_string(),
                owned(DbusValue::Str(Str::from("SM-X820"))),
            ),
            (
                "title".to_string(),
                owned(DbusValue::Str(Str::from("Song"))),
            ),
            (
                "artist".to_string(),
                owned(DbusValue::Str(Str::from("Band"))),
            ),
            ("playing".to_string(), owned(DbusValue::Bool(true))),
        ]);
        let mut shown = json!({});
        Info::from_fields(&fields).fill(&mut shown, WARN_AT);
        assert_eq!(
            shown,
            json!({
                "battery": 81, "charging": true, "low": false, "critical": false, "seconds": 2520,
                "storage_free": 82_000_000_000_u64,
                "storage_total": null, "model": "SM-X820", "android": "",
                "temperature": null, "hot": false,
                "playing": {"title": "Song", "artist": "Band", "playing": true},
            })
        );
    }

    #[test]
    fn a_warm_battery_is_hot_and_the_last_link_and_what_the_app_cannot_do_are_kept() {
        let fields = HashMap::from([
            ("temperature".to_string(), owned(DbusValue::F64(43.14))),
            (
                "lastLinked".to_string(),
                owned(DbusValue::U64(1_800_000_000)),
            ),
            (
                "unable".to_string(),
                owned(DbusValue::from(vec!["extend".to_string()])),
            ),
        ]);
        let info = Info::from_fields(&fields);
        let mut shown = json!({});
        info.fill(&mut shown, WARN_AT);
        assert_eq!(
            (&shown["temperature"], &shown["hot"]),
            (&json!(43.1), &json!(true))
        );
        assert_eq!(info.last_linked(), Some(1_800_000_000));
        assert!(info.app_cannot("extend"));
        assert!(!info.app_cannot("sound"));
    }

    #[test]
    fn nothing_playing_is_null_and_a_device_never_told_shows_nothing() {
        let mut shown = json!({});
        Info::default().fill(&mut shown, WARN_AT);
        assert_eq!(shown["playing"], Value::Null);
        assert_eq!(shown["battery"], Value::Null);
        assert_eq!(shown["charging"], false);
    }

    #[test]
    fn a_battery_at_the_chosen_warn_level_is_low_and_one_above_it_is_not() {
        let warn_at = Levels::chosen(Some(30), None).warn_at;
        let low = |percent: u32| {
            let fields = HashMap::from([("battery".to_string(), owned(DbusValue::U32(percent)))]);
            let mut shown = json!({});
            Info::from_fields(&fields).fill(&mut shown, warn_at);
            shown["low"].clone()
        };
        assert_eq!((low(30), low(31)), (json!(true), json!(false)));
    }
}
