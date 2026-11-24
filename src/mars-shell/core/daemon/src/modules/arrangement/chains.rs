use std::iter;

use super::anchoring::{Placed, ShownDevice};
use super::device_places::{Anchor, Beside, DeviceKey, Places};

#[must_use]
pub(super) fn resolved(anchor: &Anchor, places: &Places, shown: &[ShownDevice]) -> Option<Anchor> {
    let mut anchor = anchor;
    let mut passed: Vec<&DeviceKey> = Vec::new();
    loop {
        let Beside::Device(key) = &anchor.beside else {
            return Some(anchor.clone());
        };
        let parent = places.get(key)?;
        if shown.iter().any(|device| device.key == *key) {
            return Some(anchor.clone());
        }
        if passed.contains(&key) {
            return None;
        }
        passed.push(key);
        anchor = &parent.anchor;
    }
}

#[must_use]
pub(super) fn with_descendants<'a>(key: &'a DeviceKey, placed: &'a [Placed]) -> Vec<&'a DeviceKey> {
    let mut family = vec![key];
    for device in placed {
        if let Beside::Device(parent) = &device.beside
            && family.contains(&parent)
        {
            family.push(&device.key);
        }
    }
    family
}

fn parent<'a>(device: &Placed, placed: &'a [Placed]) -> Option<&'a Placed> {
    let Beside::Device(key) = &device.beside else {
        return None;
    };
    placed.iter().find(|other| other.key == *key)
}

pub(super) fn ancestors<'a>(
    device: &Placed,
    placed: &'a [Placed],
) -> impl Iterator<Item = &'a Placed> {
    iter::successors(parent(device, placed), |above| parent(above, placed))
}
