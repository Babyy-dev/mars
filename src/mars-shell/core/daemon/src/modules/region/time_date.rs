use std::time::Duration;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::{Value, json};
use tokio::fs;
use zbus::Connection;

use crate::util::bus_call::{self, Call, CallError, Target};
use crate::util::objmgr;

const SERVICE: &str = "org.freedesktop.timedate1";
const PATH: &str = "/org/freedesktop/timedate1";
const TIMEDATE: Target<'static> = Target {
    service: SERVICE,
    path: PATH,
    interface: SERVICE,
};
const LOCAL_TIME: &str = "/etc/localtime";
const ZONE_FOLDER_END: &str = "zoneinfo/";
const MAY_ASK_PASSWORD: bool = true;
const PASSWORD_ANSWERED_WITHIN: Duration = Duration::from_mins(2);
const SECONDS_PER_MINUTE: u32 = 60;
const MINUTES_PER_HOUR: u32 = 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct NetworkTime {
    pub on: bool,
    pub available: bool,
}

pub(super) struct TimeSettings {
    pub time_zone: String,
    pub network_time: NetworkTime,
}

#[derive(Clone)]
pub(super) struct TimeDate {
    connection: Connection,
}

impl TimeDate {
    pub(super) async fn connect() -> zbus::Result<TimeDate> {
        Ok(TimeDate {
            connection: objmgr::system_bus().await?,
        })
    }

    pub(super) fn bus(&self) -> Connection {
        self.connection.clone()
    }

    async fn proxy(&self) -> zbus::Result<zbus::Proxy<'static>> {
        objmgr::plain(&self.connection, SERVICE, PATH, SERVICE).await
    }

    pub(super) async fn settings(&self) -> zbus::Result<TimeSettings> {
        let proxy = self.proxy().await?;
        Ok(TimeSettings {
            time_zone: proxy.get_property("Timezone").await?,
            network_time: NetworkTime {
                on: proxy.get_property("NTP").await?,
                available: proxy.get_property("CanNTP").await?,
            },
        })
    }

    pub(super) async fn set_time_zone(&self, zone: &str) -> Result<(), CallError> {
        let body = (zone, MAY_ASK_PASSWORD);
        let call = Call::may_ask_password("SetTimezone", PASSWORD_ANSWERED_WITHIN);
        bus_call::answered(&self.connection, &TIMEDATE, &call, &body).await
    }

    pub(super) async fn set_network_time(&self, on: bool) -> Result<(), CallError> {
        let body = (on, MAY_ASK_PASSWORD);
        let call = Call::may_ask_password("SetNTP", PASSWORD_ANSWERED_WITHIN);
        bus_call::answered(&self.connection, &TIMEDATE, &call, &body).await
    }

    pub(super) async fn zone_names(&self) -> zbus::Result<Vec<String>> {
        self.proxy().await?.call("ListTimezones", &()).await
    }
}

pub(super) async fn local_time_zone() -> Option<String> {
    let target = fs::read_link(LOCAL_TIME).await.ok()?;
    let (_, zone) = target.to_str()?.split_once(ZONE_FOLDER_END)?;
    Some(zone.to_string())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Zone {
    pub id: String,
    pub city: String,
    pub area: String,
    pub offset: String,
}

impl Zone {
    #[must_use]
    pub(super) fn at(id: &str, now: Timestamp) -> Option<Zone> {
        let offset = TimeZone::get(id).ok()?.to_offset(now).seconds();
        let (area, city) = id.rsplit_once('/').unwrap_or(("", id));
        Some(Zone {
            id: id.to_string(),
            city: city.replace('_', " "),
            area: area.replace('_', " ").replace('/', " · "),
            offset: offset_words(offset),
        })
    }

    fn into_row(self) -> Value {
        let search =
            format!("{} {} {} {}", self.city, self.area, self.id, self.offset).to_lowercase();
        json!({
            "id": self.id,
            "city": self.city,
            "area": self.area,
            "offset": self.offset,
            "search": search,
        })
    }
}

fn offset_words(seconds: i32) -> String {
    if seconds == 0 {
        return "UTC".to_string();
    }
    let sign = if seconds < 0 { '-' } else { '+' };
    let minutes = seconds.unsigned_abs() / SECONDS_PER_MINUTE;
    let hours = minutes / MINUTES_PER_HOUR;
    match minutes % MINUTES_PER_HOUR {
        0 => format!("UTC{sign}{hours}"),
        past => format!("UTC{sign}{hours}:{past:02}"),
    }
}

#[must_use]
pub(super) fn zone_rows(names: &[String], now: Timestamp) -> Vec<Value> {
    let mut zones: Vec<Zone> = names.iter().filter_map(|id| Zone::at(id, now)).collect();
    zones.sort_by(|one, other| {
        one.city
            .cmp(&other.city)
            .then_with(|| one.area.cmp(&other.area))
    });
    zones.into_iter().map(Zone::into_row).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_read_as_hours_and_minutes_from_utc() {
        assert_eq!(offset_words(0), "UTC");
        assert_eq!(offset_words(19_800), "UTC+5:30");
        assert_eq!(offset_words(-10_800), "UTC-3");
        assert_eq!(offset_words(-34_200), "UTC-9:30");
    }

    #[test]
    fn a_zone_reads_as_its_city_under_its_area() {
        let zone = Zone::at("America/Argentina/Buenos_Aires", Timestamp::UNIX_EPOCH).unwrap();
        assert_eq!(zone.city, "Buenos Aires");
        assert_eq!(zone.area, "America · Argentina");
        assert_eq!(zone.offset, "UTC-3");
    }

    #[test]
    fn a_zone_without_an_area_is_its_own_city() {
        let zone = Zone::at("UTC", Timestamp::UNIX_EPOCH).unwrap();
        assert_eq!(zone.city, "UTC");
        assert_eq!(zone.area, "");
    }
}
