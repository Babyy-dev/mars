use serde_json::{Value, json};

use super::anchoring::{self, Density, Placed, ShownDevice};
use super::arranging::Arranging;
use super::chains;
use super::device_places::{DeviceKey, DevicePlace};
use super::identity;
use super::pointers::{Display, PlaceRow, Pointer, Route, Seen};
use super::things;

fn shown_device(pointer: &Pointer) -> ShownDevice {
    ShownDevice {
        key: pointer.key.clone(),
        logical: pointer.screen.size,
        physical: pointer.screen.shape.physical,
    }
}

impl Arranging {
    fn place_of(&self, key: &DeviceKey) -> Option<&DevicePlace> {
        self.remembered.as_ref()?.devices.get(key)
    }

    #[must_use]
    pub(super) fn pointer(&self, key: &DeviceKey) -> Option<&Pointer> {
        self.pointers.iter().find(|pointer| pointer.key == *key)
    }

    #[must_use]
    pub(super) fn placed_devices(&self) -> Vec<Placed> {
        let Some(remembered) = &self.remembered else {
            return Vec::new();
        };
        let shown: Vec<ShownDevice> = self.pointers.iter().map(shown_device).collect();
        anchoring::placed(
            self.in_effect(),
            &shown,
            &remembered.devices,
            &self.densities(),
        )
    }

    fn densities(&self) -> Vec<Density> {
        self.connected
            .screens
            .iter()
            .filter_map(|(id, output)| {
                let screen = self.in_effect().screens.get(id)?;
                let size = screen.logical_size();
                let diagonal_px = f64::from(size.width).hypot(f64::from(size.height));
                Some(Density {
                    screen: id.clone(),
                    px_per_mm: diagonal_px / identity::believable_diagonal_mm(output)?,
                })
            })
            .collect()
    }

    pub(super) fn devices_json(&self, placed: &[Placed]) -> Vec<Value> {
        let mut by_key: Vec<&Placed> = placed.iter().collect();
        by_key.sort_by(|a, b| a.key.cmp(&b.key));
        by_key
            .into_iter()
            .filter_map(|device| {
                let pointer = self.pointer(&device.key)?;
                let place = self.place_of(&device.key)?;
                let reach = things::Reach {
                    asked: self.pair_asked.iter().any(|(key, _)| *key == device.key),
                    through_off: self.switched_off_above(device, placed),
                };
                let mut shown =
                    things::device(pointer, device, place, self.display(&device.key), &reach);
                shown["bluetooth_audio"] = json!(self.bluetooth_audio.contains(&device.key));
                shown["pointer"] = json!(place.pointer && self.shared_with(&device.key));
                shown["face"] = things::face(self.faces.iter().find(|face| face.key == device.key));
                Some(shown)
            })
            .collect()
    }

    fn shared_with(&self, key: &DeviceKey) -> bool {
        self.pointer_shared
            .as_ref()
            .is_none_or(|shared| shared.contains(key))
    }

    fn switched_off_above(&self, device: &Placed, placed: &[Placed]) -> Option<String> {
        chains::ancestors(device, placed)
            .find(|above| {
                self.place_of(&above.key)
                    .is_some_and(|place| !place.pointer)
            })
            .and_then(|above| self.pointer(&above.key))
            .map(|above| above.name.clone())
    }

    pub(super) fn paired_json(&self) -> Vec<Value> {
        self.known_screens
            .iter()
            .map(|known| {
                json!({
                    "id": known.key.0,
                    "screen": known.screen.json(),
                    "face": things::face(self.faces.iter().find(|face| face.key == known.key)),
                })
            })
            .collect()
    }

    #[must_use]
    pub(super) fn display(&self, key: &DeviceKey) -> Option<&Display> {
        self.displays.iter().find(|display| display.key == *key)
    }

    pub(super) async fn seen(&mut self, seen: Seen) {
        match seen {
            Seen::Pointers(pointers) => self.pointers_seen(pointers).await,
            Seen::Displays(displays) => {
                self.displays = displays;
                self.publish();
            }
            Seen::Screens(known) => {
                self.known_screens = known;
                self.publish();
            }
            Seen::Faces(faces) => {
                self.faces = faces;
                self.publish();
            }
            Seen::BluetoothAudio(keys) => {
                self.bluetooth_audio = keys;
                self.publish();
            }
            Seen::PointerSharing(keys) => {
                self.pointer_shared = keys;
                self.publish();
            }
        }
    }

    async fn pointers_seen(&mut self, pointers: Vec<Pointer>) {
        self.pointers = pointers;
        let pointers = &self.pointers;
        self.pair_asked.retain(|(key, bluetooth)| {
            pointers.iter().any(|pointer| {
                pointer.key == *key
                    && pointer.bluetooth == *bluetooth
                    && pointer.route == Route::NoInput
            })
        });
        self.devices_seen().await;
        self.publish();
    }

    pub(super) async fn devices_seen(&mut self) {
        let shown: Vec<(ShownDevice, String)> = self
            .pointers
            .iter()
            .map(|pointer| (shown_device(pointer), pointer.name.clone()))
            .collect();
        let mut changed = false;
        for (device, name) in shown {
            let key = device.key.clone();
            let known = self
                .remembered
                .as_mut()
                .and_then(|remembered| remembered.devices.get_mut(&key));
            if let Some(place) = known {
                if place.name != name {
                    place.name = name;
                    changed = true;
                }
                continue;
            }
            let placed = self.placed_devices();
            let densities = self.densities();
            let first = anchoring::first_anchor(self.in_effect(), &device, &placed, &densities);
            let Some(anchor) = first else {
                continue;
            };
            let Some(remembered) = self.remembered.as_mut() else {
                return;
            };
            let place = DevicePlace {
                name,
                anchor,
                pointer: true,
            };
            remembered.devices.put_last(key, place);
            changed = true;
        }
        if changed
            && self.acting()
            && let Err(error) = self.written().await
        {
            log::warn!("arrangement: saving where the devices sit: {}", error.msg);
        }
    }

    pub(super) fn send_places(&self, placed: &[Placed]) {
        let rows: Vec<PlaceRow> = placed
            .iter()
            .filter(|device| {
                self.place_of(&device.key)
                    .is_some_and(|place| place.pointer)
            })
            .map(|device| {
                let rect = device.rect;
                (
                    device.key.0.clone(),
                    rect.at.x,
                    rect.at.y,
                    rect.size.width,
                    rect.size.height,
                )
            })
            .collect();
        self.place_rows.send_if_modified(|sent| {
            let modified = sent.as_ref() != Some(&rows);
            if modified {
                *sent = Some(rows);
            }
            modified
        });
    }
}
