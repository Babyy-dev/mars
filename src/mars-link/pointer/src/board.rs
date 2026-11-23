use std::collections::HashMap;
use std::collections::HashSet;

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
    displaying: HashSet<String>,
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

    pub fn set_displaying(&mut self, device: &str, displaying: bool) -> bool {
        if displaying {
            self.displaying.insert(device.to_owned())
        } else {
            self.displaying.remove(device)
        }
    }

    #[must_use]
    pub fn displaying(&self, device: &str) -> bool {
        self.displaying.contains(device)
    }

    #[must_use]
    pub fn pointer_place(&self, device: &str) -> Option<Rect> {
        if self.displaying.contains(device) {
            return None;
        }
        self.place(device)
    }

    pub fn forget(&mut self, device: &str) {
        self.places.remove(device);
        self.displaying.remove(device);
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
        board.set_places([("tab".to_owned(), rect)]);
        assert!(board.set_displaying("tab", true));
        assert!(!board.set_displaying("tab", true));
        assert_eq!(board.pointer_place("tab"), None);
        assert_eq!(board.place("tab"), Some(rect));
        assert!(board.set_displaying("tab", false));
        assert_eq!(board.pointer_place("tab"), Some(rect));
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
        board.set_places([("tab".to_owned(), rect), ("phone".to_owned(), rect)]);
        assert_eq!(board.set_places([("tab".to_owned(), rect)]), vec!["phone"]);
        assert_eq!(board.place("phone"), None);
        board.set_displaying("tab", true);
        board.forget("tab");
        assert_eq!(board.place("tab"), None);
        assert!(!board.displaying("tab"));
        assert_eq!(Route::word(Some(Route::Bluetooth)), "bluetooth");
    }
}
