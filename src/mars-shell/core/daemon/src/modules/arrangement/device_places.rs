use toml_edit::{Item, Table, value};

use super::identity::ScreenId;
use super::screen;

const NAME: &str = "name";
const BESIDE: &str = "beside";
const BESIDE_DEVICE: &str = "beside_device";
const SIDE: &str = "side";
const ALONG: &str = "along";
const POINTER: &str = "pointer";

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct DeviceKey(pub String);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    pub(super) const ALL: [Side; 4] = [Side::Left, Side::Right, Side::Top, Side::Bottom];

    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Right => "right",
            Side::Top => "top",
            Side::Bottom => "bottom",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Beside {
    Screen(ScreenId),
    Device(DeviceKey),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Anchor {
    pub beside: Beside,
    pub side: Side,
    pub along: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DevicePlace {
    pub name: String,
    pub anchor: Anchor,
    pub pointer: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Places(Vec<(DeviceKey, DevicePlace)>);

impl Places {
    pub(super) fn iter(&self) -> impl Iterator<Item = (&DeviceKey, &DevicePlace)> {
        self.0.iter().map(|(key, place)| (key, place))
    }

    #[must_use]
    pub(super) fn get(&self, key: &DeviceKey) -> Option<&DevicePlace> {
        self.iter()
            .find(|(known, _)| *known == key)
            .map(|(_, place)| place)
    }

    pub(super) fn get_mut(&mut self, key: &DeviceKey) -> Option<&mut DevicePlace> {
        self.0
            .iter_mut()
            .find(|(known, _)| known == key)
            .map(|(_, place)| place)
    }

    pub(super) fn put_first(&mut self, key: DeviceKey, place: DevicePlace) {
        self.0.retain(|(known, _)| *known != key);
        self.0.insert(0, (key, place));
    }

    pub(super) fn put_last(&mut self, key: DeviceKey, place: DevicePlace) {
        self.0.retain(|(known, _)| *known != key);
        self.0.push((key, place));
    }

    #[must_use]
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[must_use]
pub(super) fn table_of(place: &DevicePlace) -> Table {
    let mut table = Table::new();
    table.insert(NAME, value(place.name.as_str()));
    match &place.anchor.beside {
        Beside::Screen(screen) => table.insert(BESIDE, value(screen.0.as_str())),
        Beside::Device(device) => table.insert(BESIDE_DEVICE, value(device.0.as_str())),
    };
    table.insert(SIDE, value(place.anchor.side.as_str()));
    table.insert(ALONG, value(i64::from(place.anchor.along)));
    table.insert(POINTER, value(place.pointer));
    table
}

#[must_use]
pub(super) fn place_in(table: &Table) -> Option<DevicePlace> {
    let text = |key: &str| table.get(key).and_then(Item::as_str);
    let beside = match (text(BESIDE_DEVICE), text(BESIDE)) {
        (Some(device), _) => Beside::Device(DeviceKey(device.to_string())),
        (None, Some(screen)) => Beside::Screen(ScreenId(screen.to_string())),
        (None, None) => return None,
    };
    Some(DevicePlace {
        name: text(NAME).unwrap_or_default().to_string(),
        anchor: Anchor {
            beside,
            side: screen::named(&Side::ALL, text(SIDE)?, Side::as_str)?,
            along: table
                .get(ALONG)
                .and_then(Item::as_integer)
                .and_then(|along| i32::try_from(along).ok())?,
        },
        pointer: table.get(POINTER).and_then(Item::as_bool).unwrap_or(true),
    })
}

impl FromIterator<(DeviceKey, DevicePlace)> for Places {
    fn from_iter<I: IntoIterator<Item = (DeviceKey, DevicePlace)>>(rows: I) -> Places {
        Places(rows.into_iter().collect())
    }
}
