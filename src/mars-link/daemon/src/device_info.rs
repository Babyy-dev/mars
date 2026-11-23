use mars_link_core::NodeHandle;
use mars_link_core::Stopped;
use mars_link_proto::PublicKey;
use serde::Serialize;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;
use zbus::zvariant::SerializeDict;
use zbus::zvariant::Type;

use crate::devices::Devices;
use crate::packet::DEVICE_INFO_ASK;
use crate::packet::Packet;

const MOST_BATTERY: i64 = 100;
const MOST_MINUTES: i64 = 7 * 24 * 60;
const NOT_CHARGING: i64 = -1;
const MOST_NAME_CHARS: usize = 64;
const MOST_TRACK_CHARS: usize = 256;
const COLDEST_TENTHS: i64 = -400;
const HOTTEST_TENTHS: i64 = 1500;
const TENTHS_PER_DEGREE: f64 = 10.0;

#[derive(Clone, Debug, Default, PartialEq, SerializeDict, Type)]
#[zvariant(
    signature = "a{sv}",
    rename_all = "camelCase",
    crate = "zbus::zvariant"
)]
pub(crate) struct Info {
    battery: Option<u32>,
    charging: Option<bool>,
    full_in: Option<i32>,
    storage_free: Option<u64>,
    storage_total: Option<u64>,
    model: Option<String>,
    android: Option<String>,
    temperature: Option<f64>,
    title: Option<String>,
    artist: Option<String>,
    playing: Option<bool>,
    last_linked: Option<u64>,
    unable: Option<Vec<String>>,
}

struct Bad;

#[derive(Clone, Debug, PartialEq, Serialize, Type)]
pub(crate) struct DeviceInfoRow {
    key: String,
    info: Info,
}

impl DeviceInfoRow {
    pub(crate) fn new(key: &str, info: Info) -> Self {
        Self {
            key: key.to_owned(),
            info,
        }
    }

    pub(crate) fn key(&self) -> &str {
        &self.key
    }
}

pub(crate) async fn ask(node: &NodeHandle, registry: &Devices) -> Result<(), Stopped> {
    let devices = node.devices().await?;
    let ask = Packet::new(DEVICE_INFO_ASK, json!({})).to_bytes();
    for device in devices
        .into_iter()
        .filter(|device| device.is_linked() && registry.supports(&device.key, DEVICE_INFO_ASK))
    {
        let Ok(peer) = device.key.parse::<PublicKey>() else {
            continue;
        };
        node.send(peer, ask.clone()).await?;
    }
    Ok(())
}

impl Info {
    pub(crate) fn kept(model: Option<String>, android: Option<String>) -> Self {
        Self {
            model,
            android,
            ..Self::default()
        }
    }

    #[must_use]
    pub(crate) fn with_record(self, last_linked: Option<u64>, unable: Vec<String>) -> Self {
        Self {
            last_linked,
            unable: Some(unable),
            ..self
        }
    }

    pub(crate) fn model(&self) -> Option<&String> {
        self.model.as_ref()
    }

    pub(crate) fn android(&self) -> Option<&String> {
        self.android.as_ref()
    }

    pub(crate) fn read(body: &Value) -> Option<Self> {
        let info = Self::parse(body.as_object()?).ok()?.storage_within_total();
        (info != Self::default()).then_some(info)
    }

    fn parse(body: &Map<String, Value>) -> Result<Self, Bad> {
        let playing = match body.get("playing") {
            None | Some(Value::Null) => None,
            Some(Value::Object(playing)) => Some(playing),
            Some(_) => return Err(Bad),
        };
        Ok(Self {
            battery: field(body, "battery", battery)?,
            charging: field(body, "charging", Value::as_bool)?,
            full_in: field(body, "fullIn", full_in)?,
            storage_free: field(body, "storageFree", Value::as_u64)?,
            storage_total: field(body, "storageTotal", Value::as_u64)?,
            model: field(body, "model", |value| text(value, MOST_NAME_CHARS))?,
            android: field(body, "android", |value| text(value, MOST_NAME_CHARS))?,
            temperature: field(body, "batteryTemp", temperature)?,
            title: track(playing, "title", |value| text(value, MOST_TRACK_CHARS))?,
            artist: track(playing, "artist", |value| text(value, MOST_TRACK_CHARS))?,
            playing: track(playing, "playing", Value::as_bool)?,
            last_linked: None,
            unable: None,
        })
    }

    fn storage_within_total(mut self) -> Self {
        if let (Some(free), Some(total)) = (self.storage_free, self.storage_total) {
            self.storage_free = Some(free.min(total));
        }
        self
    }
}

fn field<T>(
    body: &Map<String, Value>,
    key: &str,
    read: impl Fn(&Value) -> Option<T>,
) -> Result<Option<T>, Bad> {
    match body.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => read(value).map(Some).ok_or(Bad),
    }
}

fn track<T>(
    playing: Option<&Map<String, Value>>,
    key: &str,
    read: impl Fn(&Value) -> Option<T>,
) -> Result<Option<T>, Bad> {
    playing.map_or(Ok(None), |playing| field(playing, key, read))
}

fn battery(value: &Value) -> Option<u32> {
    u32::try_from(value.as_i64()?.clamp(0, MOST_BATTERY)).ok()
}

fn full_in(value: &Value) -> Option<i32> {
    let minutes = value.as_i64()?;
    let minutes = if minutes < 0 {
        NOT_CHARGING
    } else {
        minutes.min(MOST_MINUTES)
    };
    i32::try_from(minutes).ok()
}

fn temperature(value: &Value) -> Option<f64> {
    let tenths = i32::try_from(value.as_i64()?.clamp(COLDEST_TENTHS, HOTTEST_TENTHS)).ok()?;
    Some(f64::from(tenths) / TENTHS_PER_DEGREE)
}

fn text(value: &Value, most: usize) -> Option<String> {
    let text: String = value
        .as_str()?
        .chars()
        .filter(|letter| !letter.is_control())
        .take(most)
        .collect();
    Some(text.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_body_is_read_and_clamped() {
        let info = Info::read(&json!({
            "battery": 140,
            "charging": true,
            "fullIn": -20,
            "storageFree": 900,
            "storageTotal": 500,
            "model": "M".repeat(100),
            "android": "16",
            "playing": {"title": "Song\n", "artist": "Band", "playing": false},
        }))
        .unwrap_or_default();
        assert_eq!(info.battery, Some(100));
        assert_eq!(info.full_in, Some(-1));
        assert_eq!(info.storage_free, Some(500));
        assert_eq!(info.model.map(|model| model.len()), Some(MOST_NAME_CHARS));
        assert_eq!(info.title.as_deref(), Some("Song"));
        assert_eq!(info.playing, Some(false));
    }

    #[test]
    fn the_battery_temperature_is_read_in_degrees() {
        let info = Info::read(&json!({"battery": 40, "batteryTemp": 431})).unwrap_or_default();
        assert!(
            info.temperature
                .is_some_and(|degrees| (degrees - 43.1).abs() < f64::EPSILON * 64.0)
        );
        let old_app = Info::read(&json!({"battery": 40})).unwrap_or_default();
        assert_eq!(old_app.temperature, None);
        assert_eq!(Info::read(&json!({"batteryTemp": "warm"})), None);
    }

    #[test]
    fn nothing_playing_leaves_the_track_untold() {
        let info = Info::read(&json!({"battery": -3, "playing": null})).unwrap_or_default();
        assert_eq!(info.battery, Some(0));
        assert_eq!(info.title, None);
        assert_eq!(info.playing, None);
    }

    #[test]
    fn a_wrong_field_drops_the_whole_body() {
        assert_eq!(Info::read(&json!({"battery": "full"})), None);
        assert_eq!(Info::read(&json!({"playing": "yes"})), None);
        assert_eq!(Info::read(&json!({"storageFree": -1})), None);
        assert_eq!(Info::read(&json!({})), None);
        assert_eq!(Info::read(&json!([1])), None);
    }

    #[test]
    fn the_row_keeps_the_signature_clients_read() {
        assert_eq!(DeviceInfoRow::SIGNATURE.to_string(), "(sa{sv})");
    }
}
