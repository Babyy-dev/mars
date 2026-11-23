use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::row::{Can, Kind, Row};
use crate::util::objmgr::Objects;

pub(super) const UDISKS: &str = "org.freedesktop.UDisks2";
pub(super) const UDISKS_ROOT: &str = "/org/freedesktop/UDisks2";
pub(super) const FILESYSTEM: &str = "org.freedesktop.UDisks2.Filesystem";
pub(super) const ENCRYPTED: &str = "org.freedesktop.UDisks2.Encrypted";
pub(super) const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const PARTITION: &str = "org.freedesktop.UDisks2.Partition";
const BLOCK_PREFIX: &str = "/org/freedesktop/UDisks2/block_devices/";
const NO_OBJECT: &str = "/";
const USER_MOUNT_TOPS: &[&str] = &["/run/media/", "/media/", "/mnt/"];
const SYSTEM_PARTITION_TYPES: &[&str] = &[
    "c12a7328-f81f-11d2-ba4b-00a0c93ec93b",
    "21686148-6449-6e6f-744e-656564454649",
    "de94bba4-06d1-4d40-a16a-bfd50179d6ac",
    "e3c9e316-0b5c-4db8-817d-f92df00215ae",
    "0xef",
    "0x27",
];
const BYTES_PER_GB: u64 = 1_000_000_000;

type Interfaces = BTreeMap<String, Map<String, Value>>;

fn text<'props>(properties: &'props Map<String, Value>, name: &str) -> &'props str {
    properties
        .get(name)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

fn flag(properties: &Map<String, Value>, name: &str) -> bool {
    properties
        .get(name)
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn object_path<'props>(properties: &'props Map<String, Value>, name: &str) -> Option<&'props str> {
    Some(text(properties, name)).filter(|path| !path.is_empty() && *path != NO_OBJECT)
}

fn byte_string(value: &Value) -> Option<String> {
    let bytes: Vec<u8> = value
        .as_array()?
        .iter()
        .map(|byte| byte.as_u64().and_then(|byte| u8::try_from(byte).ok()))
        .collect::<Option<_>>()?;
    let text = bytes.split(|byte| *byte == 0).next().unwrap_or_default();
    String::from_utf8(text.to_vec()).ok()
}

#[must_use]
pub(super) fn mount_points(interfaces: &Interfaces) -> Vec<String> {
    interfaces
        .get(FILESYSTEM)
        .and_then(|filesystem| filesystem.get("MountPoints"))
        .and_then(Value::as_array)
        .map(|points| points.iter().filter_map(byte_string).collect())
        .unwrap_or_default()
}

#[must_use]
pub(super) fn block_path(id: &str) -> Option<String> {
    let valid = !id.is_empty() && !id.contains('/') && id != "." && id != "..";
    valid.then(|| format!("{BLOCK_PREFIX}{id}"))
}

#[must_use]
pub(super) fn drive_of<'objects>(objects: &'objects Objects, block: &str) -> Option<&'objects str> {
    let properties = objects.get(block)?.get(BLOCK)?;
    if let Some(drive) = object_path(properties, "Drive") {
        return Some(drive);
    }
    let backing = object_path(properties, "CryptoBackingDevice")?;
    drive_of(objects, backing)
}

fn is_locked(interfaces: &Interfaces) -> Option<bool> {
    if interfaces.contains_key(FILESYSTEM) {
        return Some(false);
    }
    let encrypted = interfaces.get(ENCRYPTED)?;
    object_path(encrypted, "CleartextDevice")
        .is_none()
        .then_some(true)
}

fn is_cleartext(interfaces: &Interfaces) -> bool {
    interfaces
        .get(BLOCK)
        .and_then(|block| object_path(block, "CryptoBackingDevice"))
        .is_some()
}

fn is_system_partition(interfaces: &Interfaces) -> bool {
    interfaces.get(PARTITION).is_some_and(|partition| {
        let kind = text(partition, "Type").to_lowercase();
        SYSTEM_PARTITION_TYPES.contains(&kind.as_str())
    })
}

fn is_user_mount(point: &str) -> bool {
    USER_MOUNT_TOPS.iter().any(|top| point.starts_with(top))
}

fn kind_of(drive: &Map<String, Value>) -> Kind {
    let bus = text(drive, "ConnectionBus");
    if flag(drive, "Optical") || text(drive, "Media").starts_with("optical") {
        Kind::Optical
    } else if bus == "sdio" || text(drive, "Media").starts_with("flash_sd") {
        Kind::Card
    } else if bus == "usb" {
        Kind::Usb
    } else {
        Kind::Internal
    }
}

fn is_removable(drive: &Map<String, Value>) -> bool {
    flag(drive, "Removable")
        || flag(drive, "MediaRemovable")
        || matches!(text(drive, "ConnectionBus"), "usb" | "sdio")
}

fn name_of(block: &Map<String, Value>, drive: &Map<String, Value>, size: Option<u64>) -> String {
    let label = text(block, "IdLabel").trim();
    if !label.is_empty() {
        return label.to_string();
    }
    let maker = [text(drive, "Vendor").trim(), text(drive, "Model").trim()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if !maker.is_empty() {
        return maker;
    }
    let gigabytes = size.unwrap_or_default().div_ceil(BYTES_PER_GB);
    format!("{gigabytes} GB drive")
}

fn row(objects: &Objects, path: &str, interfaces: &Interfaces) -> Option<Row> {
    let block = interfaces.get(BLOCK)?;
    let locked = is_locked(interfaces)?;
    if flag(block, "HintIgnore") || is_system_partition(interfaces) {
        return None;
    }
    let points = mount_points(interfaces);
    if points.iter().any(|point| !is_user_mount(point)) {
        return None;
    }
    let drive = objects.get(drive_of(objects, path)?)?.get(DRIVE)?;
    let id = path.strip_prefix(BLOCK_PREFIX)?.to_string();
    let size = block
        .get("Size")
        .and_then(Value::as_u64)
        .filter(|size| *size > 0);
    let kind = kind_of(drive);
    let removable = is_removable(drive);
    let mounted = !points.is_empty();
    let mut row = Row::new(id, name_of(block, drive, size), kind);
    row.path = points.into_iter().next();
    row.mounted = mounted;
    row.size = size;
    row.label = text(block, "IdLabel").to_string();
    row.fs = text(block, "IdType").to_string();
    row.removable = removable;
    row.locked = locked;
    row.can = Can {
        mount: !locked && !mounted,
        unmount: mounted,
        eject: removable && !locked,
        power_off: !locked && flag(drive, "CanPowerOff"),
    };
    Some(row)
}

#[must_use]
pub(super) fn rows(objects: &Objects) -> Vec<Row> {
    let mut rows: Vec<Row> = objects
        .iter()
        .filter_map(|(path, interfaces)| row(objects, path, interfaces))
        .collect();
    rows.sort_by(|left, right| {
        (left.kind == Kind::Internal, &left.name, &left.id).cmp(&(
            right.kind == Kind::Internal,
            &right.name,
            &right.id,
        ))
    });
    rows
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Removal {
    pub unmount: Vec<String>,
    pub lock: Vec<String>,
    pub drive: String,
    pub eject: bool,
    pub power_off: bool,
}

#[must_use]
pub(super) fn removal(objects: &Objects, block: &str) -> Option<Removal> {
    let drive_path = drive_of(objects, block)?;
    let drive = objects.get(drive_path)?.get(DRIVE)?;
    let on_drive: Vec<(&String, &Interfaces)> = objects
        .iter()
        .filter(|(path, _)| drive_of(objects, path) == Some(drive_path))
        .collect();
    let mut mounted: Vec<(&String, &Interfaces)> = on_drive
        .iter()
        .copied()
        .filter(|(_, interfaces)| !mount_points(interfaces).is_empty())
        .collect();
    mounted.sort_by_key(|(_, interfaces)| !is_cleartext(interfaces));
    let unmount = mounted.into_iter().map(|(path, _)| path.clone()).collect();
    let lock = on_drive
        .iter()
        .filter(|(_, interfaces)| {
            interfaces
                .get(ENCRYPTED)
                .and_then(|encrypted| object_path(encrypted, "CleartextDevice"))
                .is_some()
        })
        .map(|(path, _)| (*path).clone())
        .collect();
    Some(Removal {
        unmount,
        lock,
        drive: drive_path.to_string(),
        eject: flag(drive, "Ejectable"),
        power_off: flag(drive, "CanPowerOff"),
    })
}

#[cfg(test)]
mod tests;
