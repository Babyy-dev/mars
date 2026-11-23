pub(crate) mod advert;
pub(crate) mod agent;
pub(crate) mod app;
pub(crate) mod follow;

use std::collections::HashMap;

use zbus::Connection;
use zbus::fdo::ObjectManagerProxy;
use zbus::zvariant::OwnedObjectPath;
use zbus::zvariant::OwnedValue;

use crate::shared::AdapterSeen;
use crate::shared::DeviceSeen;

pub const BLUEZ: &str = "org.bluez";
pub(crate) const ADAPTER: &str = "org.bluez.Adapter1";
pub(crate) const DEVICE: &str = "org.bluez.Device1";
pub(crate) const GATT_MANAGER: &str = "org.bluez.GattManager1";
pub const ADVERTISING: &str = "org.bluez.LEAdvertisingManager1";
pub(crate) const AGENT_MANAGER: &str = "org.bluez.AgentManager1";
pub(crate) const TRANSPORT: &str = "org.bluez.MediaTransport1";
pub(crate) const SOUND_PROFILES: &[&str] = &[
    "0000110a-0000-1000-8000-00805f9b34fb",
    "0000110b-0000-1000-8000-00805f9b34fb",
    "0000110c-0000-1000-8000-00805f9b34fb",
    "0000110e-0000-1000-8000-00805f9b34fb",
    "00001108-0000-1000-8000-00805f9b34fb",
    "00001112-0000-1000-8000-00805f9b34fb",
    "0000111e-0000-1000-8000-00805f9b34fb",
    "0000111f-0000-1000-8000-00805f9b34fb",
];
pub(crate) const APP_PATH: &str = "/org/mars/Link/hid";
pub(crate) const ADVERT_PATH: &str = "/org/mars/Link/hid_advert";
pub(crate) const AGENT_PATH: &str = "/org/mars/Link/bluetooth_agent";
const ALREADY_EXISTS: &str = "org.bluez.Error.AlreadyExists";
const DOES_NOT_EXIST: &str = "org.bluez.Error.DoesNotExist";

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.Error")]
pub(crate) enum BluezError {
    #[zbus(error)]
    ZBus(zbus::Error),
    Failed(String),
    NotPermitted(String),
    NotAuthorized(String),
    InvalidOffset(String),
    NotSupported(String),
    Rejected(String),
    Canceled(String),
}

pub(crate) type Properties = HashMap<String, OwnedValue>;
pub(crate) type Objects = HashMap<OwnedObjectPath, HashMap<String, Properties>>;

pub(crate) async fn objects(system: &Connection) -> zbus::Result<Objects> {
    let objects = ObjectManagerProxy::builder(system)
        .destination(BLUEZ)?
        .path("/")?
        .build()
        .await?
        .get_managed_objects()
        .await?;
    Ok(objects
        .into_iter()
        .map(|(path, interfaces)| {
            let interfaces = interfaces
                .into_iter()
                .map(|(name, properties)| (name.to_string(), properties))
                .collect();
            (path, interfaces)
        })
        .collect())
}

pub async fn adapter_with(system: &Connection, interface: &str) -> zbus::Result<Option<String>> {
    Ok(objects(system)
        .await?
        .into_iter()
        .find(|(_, interfaces)| interfaces.contains_key(interface))
        .map(|(path, _)| path.to_string()))
}

pub(crate) fn text(properties: &Properties, name: &str) -> Option<String> {
    properties
        .get(name)
        .and_then(|value| String::try_from(value.try_clone().ok()?).ok())
}

pub(crate) fn flag(properties: &Properties, name: &str) -> Option<bool> {
    properties
        .get(name)
        .and_then(|value| bool::try_from(value).ok())
}

pub(crate) fn adapter_of(objects: &Objects) -> Option<AdapterSeen> {
    let mut adapters: Vec<(&OwnedObjectPath, &Properties)> = objects
        .iter()
        .filter(|(_, interfaces)| interfaces.contains_key(GATT_MANAGER))
        .filter_map(|(path, interfaces)| Some((path, interfaces.get(ADAPTER)?)))
        .collect();
    adapters.sort_by(|left, right| left.0.as_str().cmp(right.0.as_str()));
    let (path, properties) = adapters.first()?;
    Some(AdapterSeen {
        path: path.to_string(),
        address: text(properties, "Address").unwrap_or_default(),
        alias: text(properties, "Alias").unwrap_or_default(),
    })
}

pub(crate) fn device_seen(properties: &Properties, known: Option<&DeviceSeen>) -> DeviceSeen {
    let mut seen = known.cloned().unwrap_or_default();
    if let Some(address) = text(properties, "Address") {
        seen.address = address;
    }
    if let Some(connected) = flag(properties, "Connected") {
        seen.connected = connected;
    }
    if let Some(bonded) = flag(properties, "Bonded").or_else(|| flag(properties, "Paired")) {
        seen.bonded = bonded;
    }
    if let Some(trusted) = flag(properties, "Trusted") {
        seen.trusted = trusted;
    }
    seen
}

pub(crate) fn transports_of(objects: &Objects) -> Vec<String> {
    objects
        .iter()
        .filter(|(_, interfaces)| interfaces.contains_key(TRANSPORT))
        .map(|(path, _)| path.to_string())
        .collect()
}

pub(crate) fn devices_of(objects: &Objects) -> Vec<(String, DeviceSeen)> {
    objects
        .iter()
        .filter_map(|(path, interfaces)| {
            let properties = interfaces.get(DEVICE)?;
            Some((path.to_string(), device_seen(properties, None)))
        })
        .collect()
}

pub fn tolerate_repeats(call: zbus::Result<zbus::Message>) -> zbus::Result<()> {
    match call {
        Ok(_) => Ok(()),
        Err(zbus::Error::MethodError(name, _, _))
            if name.as_str() == ALREADY_EXISTS || name.as_str() == DOES_NOT_EXIST =>
        {
            Ok(())
        }
        Err(error) => Err(error),
    }
}
