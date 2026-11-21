use std::collections::HashMap;
use std::time::Duration;

use serde_json::Value;
use serde_json::json;
use tokio::time;
use zbus::Connection;
use zbus::Proxy;
use zbus::fdo::PropertiesProxy;
use zbus::names::InterfaceName;
use zbus::zvariant;
use zbus::zvariant::ObjectPath;
use zbus::zvariant::OwnedValue;

use super::art;

pub(super) const NAME_PREFIX: &str = "org.mpris.MediaPlayer2.";
pub(super) const OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";
const ROOT_INTERFACE: &str = "org.mpris.MediaPlayer2";
const PLAYER_INTERFACE: &str = "org.mpris.MediaPlayer2.Player";
const CALL_TIMEOUT: Duration = Duration::from_secs(3);
const MICROS_PER_MILLI: i64 = 1000;
const MAX_PERCENT: i64 = 100;
const UNKNOWN: i64 = -1;

#[derive(Debug, thiserror::Error)]
pub(super) enum PlayerError {
    #[error("D-Bus: {0}")]
    Bus(#[from] zbus::Error),
    #[error("D-Bus: {0}")]
    Fdo(#[from] zbus::fdo::Error),
    #[error("name: {0}")]
    Name(#[from] zbus::names::Error),
    #[error("value: {0}")]
    Value(#[from] zvariant::Error),
    #[error("the player did not answer in time")]
    Timeout,
    #[error("unknown action {0}")]
    UnknownAction(String),
}

type Properties = HashMap<String, OwnedValue>;

pub(super) async fn identity(bus: &Connection, name: &str) -> Result<String, PlayerError> {
    let value = within(async {
        Ok(properties(bus, name)
            .await?
            .get(interface(ROOT_INTERFACE), "Identity")
            .await?)
    })
    .await?;
    Ok(String::try_from(value)?)
}

pub(super) async fn status(
    bus: &Connection,
    name: &str,
    label: &str,
) -> Result<Value, PlayerError> {
    within(async {
        let proxy = properties(bus, name).await?;
        let all = proxy.get_all(interface(PLAYER_INTERFACE)).await?;
        let position = proxy
            .get(interface(PLAYER_INTERFACE), "Position")
            .await
            .ok()
            .and_then(|value| i64::try_from(&value).ok());
        Ok(status_body(label, &all, position))
    })
    .await
}

fn status_body(label: &str, all: &Properties, position: Option<i64>) -> Value {
    let metadata = all
        .get("Metadata")
        .and_then(|value| Properties::try_from(value.try_clone().ok()?).ok())
        .unwrap_or_default();
    let text = |key: &str| {
        metadata
            .get(key)
            .and_then(|value| value.downcast_ref::<&str>().ok())
            .unwrap_or_default()
            .to_owned()
    };
    let artist = metadata
        .get("xesam:artist")
        .and_then(|value| Vec::<String>::try_from(value.try_clone().ok()?).ok())
        .map(|artists| artists.join(", "))
        .unwrap_or_default();
    let length = metadata.get("mpris:length").and_then(integer);
    let flag = |key: &str| {
        all.get(key)
            .and_then(|value| value.downcast_ref::<bool>().ok())
            .unwrap_or(true)
    };
    let volume = all
        .get("Volume")
        .and_then(|value| value.downcast_ref::<f64>().ok())
        .map_or(UNKNOWN, percent_of);
    let mut body = json!({
        "player": label,
        "title": text("xesam:title"),
        "artist": artist,
        "album": text("xesam:album"),
        "isPlaying": all
            .get("PlaybackStatus")
            .and_then(|value| value.downcast_ref::<&str>().ok())
            == Some("Playing"),
        "canPlay": flag("CanPlay"),
        "canPause": flag("CanPause"),
        "canGoNext": flag("CanGoNext"),
        "canGoPrevious": flag("CanGoPrevious"),
        "canSeek": flag("CanSeek"),
        "pos": position.map_or(0, |micros| micros / MICROS_PER_MILLI),
        "length": length.map_or(UNKNOWN, |micros| micros / MICROS_PER_MILLI),
        "volume": volume,
        "albumArtUrl": art::advertised(&text("mpris:artUrl")),
    });
    add_optional(&mut body, all, &text("xesam:url"));
    body
}

pub(super) async fn art_url(bus: &Connection, name: &str) -> Result<String, PlayerError> {
    within(async {
        let metadata = properties(bus, name)
            .await?
            .get(interface(PLAYER_INTERFACE), "Metadata")
            .await?;
        let url = Properties::try_from(metadata)?
            .get("mpris:artUrl")
            .and_then(|value| value.downcast_ref::<&str>().ok())
            .map(art::advertised)
            .unwrap_or_default();
        Ok(url)
    })
    .await
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a volume fraction is a small number, rounded"
)]
fn percent_of(fraction: f64) -> i64 {
    (fraction * 100.0).round() as i64
}

fn add_optional(body: &mut Value, all: &Properties, url: &str) {
    if url.starts_with("http://") || url.starts_with("https://") {
        body["url"] = Value::from(url);
    }
    if let Some(mode) = all
        .get("LoopStatus")
        .and_then(|value| value.downcast_ref::<&str>().ok())
    {
        body["loopStatus"] = Value::from(mode);
    }
    if let Some(shuffle) = all
        .get("Shuffle")
        .and_then(|value| value.downcast_ref::<bool>().ok())
    {
        body["shuffle"] = Value::from(shuffle);
    }
}

fn integer(value: &OwnedValue) -> Option<i64> {
    i64::try_from(value).ok().or_else(|| {
        u64::try_from(value)
            .ok()
            .and_then(|micros| i64::try_from(micros).ok())
    })
}

pub(super) async fn act(bus: &Connection, name: &str, action: &str) -> Result<(), PlayerError> {
    let method = match action {
        "Play" | "Pause" | "PlayPause" | "Next" | "Previous" | "Stop" => action,
        other => return Err(PlayerError::UnknownAction(other.to_owned())),
    };
    within(async {
        player(bus, name).await?.call_method(method, &()).await?;
        Ok(())
    })
    .await
}

pub(super) async fn seek(bus: &Connection, name: &str, micros: i64) -> Result<(), PlayerError> {
    within(async {
        player(bus, name)
            .await?
            .call_method("Seek", &(micros,))
            .await?;
        Ok(())
    })
    .await
}

pub(super) async fn set_position(
    bus: &Connection,
    name: &str,
    millis: i64,
) -> Result<(), PlayerError> {
    within(async {
        let target = millis.saturating_mul(MICROS_PER_MILLI);
        let proxy = properties(bus, name).await?;
        let metadata = proxy
            .get(interface(PLAYER_INTERFACE), "Metadata")
            .await
            .ok()
            .and_then(|value| Properties::try_from(value).ok());
        let track = metadata
            .and_then(|metadata| metadata.get("mpris:trackid").map(OwnedValue::try_clone))
            .transpose()?
            .and_then(|value| track_path(&value));
        let player = player(bus, name).await?;
        if let Some(track) = track {
            player.call_method("SetPosition", &(track, target)).await?;
        } else {
            let current = proxy
                .get(interface(PLAYER_INTERFACE), "Position")
                .await
                .ok()
                .and_then(|value| i64::try_from(&value).ok())
                .unwrap_or_default();
            player.call_method("Seek", &(target - current,)).await?;
        }
        Ok(())
    })
    .await
}

fn track_path(value: &OwnedValue) -> Option<ObjectPath<'static>> {
    let text = value
        .downcast_ref::<ObjectPath<'_>>()
        .map(|path| path.as_str().to_owned())
        .or_else(|_| value.downcast_ref::<&str>().map(str::to_owned))
        .ok()?;
    ObjectPath::try_from(text).ok()
}

pub(super) async fn set_volume(
    bus: &Connection,
    name: &str,
    percent: i64,
) -> Result<(), PlayerError> {
    let fraction = f64::from(i32::try_from(percent.clamp(0, MAX_PERCENT)).unwrap_or_default())
        / f64::from(i32::try_from(MAX_PERCENT).unwrap_or(1));
    set_property(bus, name, "Volume", zvariant::Value::from(fraction)).await
}

pub(super) async fn set_loop_status(
    bus: &Connection,
    name: &str,
    mode: &str,
) -> Result<(), PlayerError> {
    set_property(bus, name, "LoopStatus", zvariant::Value::from(mode)).await
}

pub(super) async fn set_shuffle(bus: &Connection, name: &str, on: bool) -> Result<(), PlayerError> {
    set_property(bus, name, "Shuffle", zvariant::Value::from(on)).await
}

async fn set_property(
    bus: &Connection,
    name: &str,
    property: &str,
    value: zvariant::Value<'_>,
) -> Result<(), PlayerError> {
    within(async {
        properties(bus, name)
            .await?
            .set(interface(PLAYER_INTERFACE), property, value)
            .await?;
        Ok(())
    })
    .await
}

async fn within<T>(work: impl Future<Output = Result<T, PlayerError>>) -> Result<T, PlayerError> {
    time::timeout(CALL_TIMEOUT, work)
        .await
        .map_err(|_| PlayerError::Timeout)?
}

fn interface(name: &'static str) -> InterfaceName<'static> {
    InterfaceName::from_static_str_unchecked(name)
}

async fn properties(bus: &Connection, name: &str) -> Result<PropertiesProxy<'static>, PlayerError> {
    Ok(PropertiesProxy::builder(bus)
        .destination(name.to_owned())?
        .path(OBJECT_PATH)?
        .build()
        .await?)
}

async fn player(bus: &Connection, name: &str) -> Result<Proxy<'static>, PlayerError> {
    Ok(Proxy::new(bus, name.to_owned(), OBJECT_PATH, PLAYER_INTERFACE).await?)
}
