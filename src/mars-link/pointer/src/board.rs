use std::collections::HashMap;

use crate::chain::Shown;
use crate::edges::Rect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Cable,
    Bluetooth,
}

impl Route {
    #[must_use]
    pub fn word(route: Option<Route>) -> &'static str {
        match route {
            Some(Route::Cable) => "cable",
            Some(Route::Bluetooth) => "bluetooth",
            None => "",
        }
    }
}

#[derive(Debug, Default)]
pub struct Board {
    places: HashMap<String, Rect>,
    outputs: HashMap<String, Rect>,
}

impl Board {
    pub fn set_places(&mut self, places: impl IntoIterator<Item = (String, Rect)>) -> Vec<String> {
        let places: HashMap<String, Rect> = places.into_iter().collect();
        let gone = self
            .places
            .keys()
            .filter(|device| !places.contains_key(*device))
            .cloned()
            .collect();
        self.places = places;
        gone
    }

    pub fn set_output(&mut self, device: &str, output: Option<Rect>) -> bool {
        let before = match output {
            Some(output) => self.outputs.insert(device.to_owned(), output),
            None => self.outputs.remove(device),
        };
        before != output
    }

    #[must_use]
    pub fn displaying(&self, device: &str) -> bool {
        self.outputs.contains_key(device)
    }

    #[must_use]
    pub fn shown(&self, device: &str) -> Option<Shown> {
        Some(Shown {
            place: self.place(device)?,
            output: *self.outputs.get(device)?,
        })
    }

    #[must_use]
    pub fn pointer_place(&self, device: &str) -> Option<Rect> {
        if self.displaying(device) {
            return None;
        }
        self.place(device)
    }

    #[must_use]
    pub fn places_but(&self, device: &str) -> Vec<Rect> {
        let mut others: Vec<(&String, &Rect)> = self
            .places
            .iter()
            .filter(|(other, _)| other.as_str() != device)
            .collect();
        others.sort_unstable_by_key(|(other, _)| *other);
        others.into_iter().map(|(_, place)| *place).collect()
    }

    pub fn forget(&mut self, device: &str) {
        self.places.remove(device);
        self.outputs.remove(device);
    }

    #[must_use]
    pub fn place(&self, device: &str) -> Option<Rect> {
        self.places.get(device).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_used_as_a_display_has_no_place_for_the_pointer() {
        let mut board = Board::default();
        let rect = Rect {
            x: 1800,
            y: 0,
            width: 1400,
            height: 876,
        };
        let output = Rect {
            height: 875,
            ..rect
        };
        board.set_places([("tab".to_owned(), rect)]);
        assert!(board.set_output("tab", Some(output)));
        assert!(!board.set_output("tab", Some(output)));
        assert_eq!(board.pointer_place("tab"), None);
        assert_eq!(board.place("tab"), Some(rect));
        assert_eq!(
            board.shown("tab"),
            Some(Shown {
                place: rect,
                output
            })
        );
        assert!(board.set_output("tab", Some(rect)));
        assert!(board.set_output("tab", None));
        assert!(!board.set_output("tab", None));
        assert_eq!(board.pointer_place("tab"), Some(rect));
        assert_eq!(board.shown("tab"), None);
    }

    #[test]
    fn places_are_replaced_as_a_set_and_forgetting_drops_both() {
        let mut board = Board::default();
        let rect = Rect {
            x: 1800,
            y: 0,
            width: 1400,
            height: 876,
        };
        let far = Rect { x: 3200, ..rect };
        let near = Rect { x: -1400, ..rect };
        for order in [["a", "b", "c"], ["c", "b", "a"], ["b", "c", "a"]] {
            let places = order.map(|device| {
                let place = match device {
                    "a" => near,
                    "b" => far,
                    _ => rect,
                };
                (device.to_owned(), place)
            });
            board.set_places(places);
            assert_eq!(board.places_but("c"), vec![near, far]);
        }
        board.set_places([("tab".to_owned(), rect), ("phone".to_owned(), rect)]);
        assert_eq!(board.set_places([("tab".to_owned(), rect)]), vec!["phone"]);
        assert_eq!(board.place("phone"), None);
        board.set_output("tab", Some(rect));
        assert_eq!(board.places_but("phone"), vec![rect]);
        assert!(board.places_but("tab").is_empty());
        board.forget("tab");
        assert_eq!(board.place("tab"), None);
        assert!(!board.displaying("tab"));
        assert_eq!(Route::word(Some(Route::Bluetooth)), "bluetooth");
    }
}
