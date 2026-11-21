use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;

use mars_link_core::DeviceView;
use mars_link_core::NodeHandle;
use mars_link_core::Stopped;
use mars_link_core::Via;
use mars_link_core::lock;
use mars_link_pointer::Board;
use mars_link_pointer::Display;
use mars_link_pointer::Event;
use mars_link_pointer::Linked;
use mars_link_pointer::Rect;
use mars_link_pointer::Route;
use mars_link_pointer::Screen;
use mars_link_pointer::board::PointerRow as BoardRow;
use mars_link_pointer::screen::Bounds;
use mars_link_pointer::screen::Fold;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;
use zbus::zvariant::Type;

use crate::bluetooth::BluetoothRoute;
use crate::reach::linked_through_group;
use crate::universal::Universal;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Type)]
pub(crate) struct Edges {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Type)]
pub(crate) struct FoldRow {
    pub(crate) line: String,
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
    pub(crate) state: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Type)]
pub(crate) struct PointerRow {
    pub(crate) key: String,
    pub(crate) name: String,
    pub(crate) route: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rotation: u32,
    pub(crate) width_mm: f64,
    pub(crate) height_mm: f64,
    pub(crate) corners: Vec<u32>,
    pub(crate) cutouts: Vec<Edges>,
    pub(crate) folds: Vec<FoldRow>,
    pub(crate) bluetooth: String,
    pub(crate) link: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BluetoothState {
    Off,
    Unpaired,
    Paired,
    Reachable,
}

impl BluetoothState {
    pub(crate) fn of(running: bool, paired: bool, reachable: bool) -> Self {
        match (running, paired, reachable) {
            (false, _, _) => BluetoothState::Off,
            (true, _, true) => BluetoothState::Reachable,
            (true, true, false) => BluetoothState::Paired,
            (true, false, false) => BluetoothState::Unpaired,
        }
    }

    pub(crate) fn word(self) -> &'static str {
        match self {
            BluetoothState::Off => "off",
            BluetoothState::Unpaired => "unpaired",
            BluetoothState::Paired => "paired",
            BluetoothState::Reachable => "reachable",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Link {
    Cable,
    WifiDirect,
    Wifi,
}

impl Link {
    pub(crate) fn of(device: &DeviceView) -> Self {
        match device.via {
            Some(Via::Cable) => Link::Cable,
            _ if linked_through_group(device) => Link::WifiDirect,
            _ => Link::Wifi,
        }
    }

    pub(crate) fn word(self) -> &'static str {
        match self {
            Link::Cable => "cable",
            Link::WifiDirect => "wifi_direct",
            Link::Wifi => "wifi",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Type)]
pub(crate) struct PlaceRow {
    pub(crate) device: String,
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Type)]
pub(crate) struct ScreenRow {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rotation: u32,
    pub(crate) width_mm: f64,
    pub(crate) height_mm: f64,
    pub(crate) corners: Vec<u32>,
    pub(crate) cutouts: Vec<Edges>,
    pub(crate) folds: Vec<FoldRow>,
}

#[derive(Clone, Default)]
pub(crate) struct Pointers {
    board: Arc<Mutex<Board>>,
    universal: Option<Universal>,
    bluetooth: Option<BluetoothRoute>,
}

impl Pointers {
    pub(crate) fn new(universal: Option<Universal>) -> Self {
        Pointers {
            board: Arc::default(),
            universal,
            bluetooth: None,
        }
    }

    pub(crate) fn with_bluetooth(mut self, bluetooth: Option<BluetoothRoute>) -> Self {
        self.bluetooth = bluetooth;
        self
    }

    pub(crate) fn bluetooth(&self) -> Option<&BluetoothRoute> {
        self.bluetooth.as_ref()
    }

    fn board(&self) -> MutexGuard<'_, Board> {
        lock(&self.board)
    }

    fn tell(&self, event: Event) {
        if let Some(universal) = &self.universal {
            universal.event(event);
        }
    }

    pub(crate) fn holder(&self) -> Option<String> {
        self.universal.as_ref().and_then(Universal::holder)
    }

    pub(crate) fn sharing(&self) -> bool {
        self.universal.as_ref().is_some_and(Universal::sharing)
    }

    pub(crate) fn set_sharing(&self, on: bool) {
        if let Some(universal) = &self.universal {
            universal.set_sharing(on);
        }
    }

    pub(crate) fn display_told(&self, device: &str, body: Value) -> bool {
        match serde_json::from_value::<Screen>(body) {
            Ok(screen) => {
                let display = screen.display;
                let changed = self.board().set_screen(device, screen);
                if changed {
                    self.tell(Event::Display {
                        device: device.to_owned(),
                        display,
                    });
                }
                changed
            }
            Err(error) => {
                log::debug!("{device} told a display that doesn't add up: {error}");
                false
            }
        }
    }

    pub(crate) async fn rows(&self, node: &NodeHandle) -> Result<Vec<PointerRow>, Stopped> {
        let devices: Vec<DeviceView> = node
            .devices()
            .await?
            .into_iter()
            .filter(|device| device.via.is_some())
            .collect();
        let links: HashMap<String, Link> = devices
            .iter()
            .map(|device| (device.key.clone(), Link::of(device)))
            .collect();
        let linked: Vec<Linked> = devices
            .into_iter()
            .map(|device| Linked {
                route: route(device.via, self.bluetooth_reaches(&device.key)),
                key: device.key,
                name: device.name,
            })
            .collect();
        let rows = self.board().rows(linked);
        Ok(rows
            .into_iter()
            .map(|row| {
                let state = self.bluetooth_state(&row.key);
                let link = links.get(&row.key).copied().unwrap_or(Link::Wifi);
                dbus_row(row, state, link)
            })
            .collect())
    }

    pub(crate) fn place(&self, rows: Vec<PlaceRow>) {
        let places = rows
            .into_iter()
            .filter(|row| row.width > 0 && row.height > 0)
            .map(|row| {
                let place = Rect {
                    x: row.x,
                    y: row.y,
                    width: row.width,
                    height: row.height,
                };
                (row.device, place)
            });
        let places: Vec<(String, Rect)> = places.collect();
        let gone = self.board().set_places(places.clone());
        for device in gone {
            self.tell(Event::Placed {
                device,
                place: None,
            });
        }
        for (device, _) in places {
            let place = self.board().pointer_place(&device);
            self.tell(Event::Placed { device, place });
        }
    }

    pub(crate) fn display_and_place(&self, device: &str) -> (Option<Display>, Option<Rect>) {
        let board = self.board();
        (board.display(device), board.place(device))
    }

    pub(crate) fn set_displaying(&self, device: &str, displaying: bool) {
        let place = {
            let mut board = self.board();
            if !board.set_displaying(device, displaying) {
                return;
            }
            board.pointer_place(device)
        };
        self.tell(Event::Placed {
            device: device.to_owned(),
            place,
        });
    }

    fn bluetooth_state(&self, device: &str) -> BluetoothState {
        match &self.bluetooth {
            None => BluetoothState::Off,
            Some(bluetooth) => {
                BluetoothState::of(true, bluetooth.paired(device), bluetooth.reachable(device))
            }
        }
    }

    fn bluetooth_reaches(&self, device: &str) -> bool {
        self.bluetooth
            .as_ref()
            .is_some_and(|bluetooth| bluetooth.reachable(device))
    }

    pub(crate) fn forget(&self, device: &str) {
        if let Some(bluetooth) = &self.bluetooth {
            bluetooth.forget(device);
        }
        self.board().forget(device);
        self.tell(Event::LinkLost {
            device: device.to_owned(),
        });
        self.tell(Event::Placed {
            device: device.to_owned(),
            place: None,
        });
    }
}

fn route(via: Option<Via>, bluetooth: bool) -> Option<Route> {
    match via {
        Some(Via::Cable) => Some(Route::Cable),
        Some(Via::Network) | None if bluetooth => Some(Route::Bluetooth),
        Some(Via::Network) | None => None,
    }
}

fn edges(bounds: Bounds) -> Edges {
    Edges {
        left: bounds.left,
        top: bounds.top,
        right: bounds.right,
        bottom: bounds.bottom,
    }
}

fn fold_row(fold: Fold) -> FoldRow {
    FoldRow {
        line: fold.line.word().to_owned(),
        left: fold.bounds.left,
        top: fold.bounds.top,
        right: fold.bounds.right,
        bottom: fold.bounds.bottom,
        state: fold.state.word().to_owned(),
    }
}

pub(crate) fn screen_row(screen: &Screen) -> ScreenRow {
    let (width, height) = screen.display.logical_size();
    let (width_mm, height_mm) = screen.size_mm().unwrap_or_default();
    ScreenRow {
        width,
        height,
        rotation: screen.display.rotation(),
        width_mm,
        height_mm,
        corners: screen.logical_corners().map(Vec::from).unwrap_or_default(),
        cutouts: screen.logical_cutouts().into_iter().map(edges).collect(),
        folds: screen.logical_folds().into_iter().map(fold_row).collect(),
    }
}

fn dbus_row(row: BoardRow, bluetooth: BluetoothState, link: Link) -> PointerRow {
    let (width_mm, height_mm) = row.size_mm.unwrap_or_default();
    PointerRow {
        key: row.key,
        name: row.name,
        route: row.route.to_owned(),
        width: row.width,
        height: row.height,
        rotation: row.rotation,
        width_mm,
        height_mm,
        corners: row.corners.map(Vec::from).unwrap_or_default(),
        cutouts: row.cutouts.into_iter().map(edges).collect(),
        folds: row.folds.into_iter().map(fold_row).collect(),
        bluetooth: bluetooth.word().to_owned(),
        link: link.word().to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use zbus::zvariant::Type;

    use super::*;

    type WireEdges = (i32, i32, i32, i32);
    type WireFold = (String, i32, i32, i32, i32, String);

    #[test]
    fn rows_keep_the_tuple_signatures_clients_read() {
        assert_eq!(Edges::SIGNATURE, WireEdges::SIGNATURE);
        assert_eq!(FoldRow::SIGNATURE, WireFold::SIGNATURE);
        assert_eq!(
            PointerRow::SIGNATURE,
            <(
                String,
                String,
                String,
                u32,
                u32,
                u32,
                f64,
                f64,
                Vec<u32>,
                Vec<WireEdges>,
                Vec<WireFold>,
                String,
                String,
            )>::SIGNATURE
        );
        assert_eq!(
            PlaceRow::SIGNATURE,
            <(String, i32, i32, i32, i32)>::SIGNATURE
        );
        assert_eq!(
            ScreenRow::SIGNATURE,
            <(
                u32,
                u32,
                u32,
                f64,
                f64,
                Vec<u32>,
                Vec<WireEdges>,
                Vec<WireFold>
            )>::SIGNATURE
        );
        assert_eq!(
            PointerRow::SIGNATURE.to_string(),
            "(sssuuuddaua(iiii)a(siiiis)ss)"
        );
    }

    #[test]
    fn bluetooth_state_tells_off_unpaired_paired_and_reachable() {
        assert_eq!(BluetoothState::of(false, true, true), BluetoothState::Off);
        assert_eq!(
            BluetoothState::of(true, false, false),
            BluetoothState::Unpaired
        );
        assert_eq!(
            BluetoothState::of(true, true, false),
            BluetoothState::Paired
        );
        assert_eq!(
            BluetoothState::of(true, true, true),
            BluetoothState::Reachable
        );
        assert_eq!(BluetoothState::Off.word(), "off");
        assert_eq!(BluetoothState::Unpaired.word(), "unpaired");
        assert_eq!(BluetoothState::Paired.word(), "paired");
        assert_eq!(BluetoothState::Reachable.word(), "reachable");
    }
}
