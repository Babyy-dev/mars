use std::collections::HashMap;
use std::collections::HashSet;

use crate::display::Display;
use crate::edges::Rect;
use crate::screen::Bounds;
use crate::screen::Fold;
use crate::screen::Screen;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Linked {
    pub key: String,
    pub name: String,
    pub route: Option<Route>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PointerRow {
    pub key: String,
    pub name: String,
    pub route: &'static str,
    pub width: u32,
    pub height: u32,
    pub rotation: u32,
    pub size_mm: Option<(f64, f64)>,
    pub corners: Option<[u32; 4]>,
    pub cutouts: Vec<Bounds>,
    pub folds: Vec<Fold>,
}

#[derive(Debug, Default)]
pub struct Board {
    screens: HashMap<String, Screen>,
    places: HashMap<String, Rect>,
    displaying: HashSet<String>,
}

impl Board {
    pub fn set_screen(&mut self, device: &str, screen: Screen) -> bool {
        let changed = self.screens.get(device) != Some(&screen);
        self.screens.insert(device.to_owned(), screen);
        changed
    }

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
    pub fn pointer_place(&self, device: &str) -> Option<Rect> {
        if self.displaying.contains(device) {
            return None;
        }
        self.place(device)
    }

    pub fn forget(&mut self, device: &str) {
        self.screens.remove(device);
        self.places.remove(device);
        self.displaying.remove(device);
    }

    #[must_use]
    pub fn display(&self, device: &str) -> Option<Display> {
        self.screens.get(device).map(|screen| screen.display)
    }

    #[must_use]
    pub fn place(&self, device: &str) -> Option<Rect> {
        self.places.get(device).copied()
    }

    #[must_use]
    pub fn rows(&self, linked: impl IntoIterator<Item = Linked>) -> Vec<PointerRow> {
        linked
            .into_iter()
            .filter_map(|device| {
                let screen = self.screens.get(&device.key)?;
                let (width, height) = screen.display.logical_size();
                Some(PointerRow {
                    route: Route::word(device.route),
                    key: device.key,
                    name: device.name,
                    width,
                    height,
                    rotation: screen.display.rotation(),
                    size_mm: screen.size_mm(),
                    corners: screen.logical_corners(),
                    cutouts: screen.logical_cutouts(),
                    folds: screen.logical_folds(),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(width: u32, height: u32, rotation: u32) -> Screen {
        Screen {
            display: Display::new(width, height, rotation, 320).expect("valid"),
            dpi: None,
            corners: None,
            cutouts: Vec::new(),
            folds: Vec::new(),
        }
    }

    fn linked(key: &str, route: Option<Route>) -> Linked {
        Linked {
            key: key.to_owned(),
            name: format!("{key} name"),
            route,
        }
    }

    #[test]
    fn only_devices_that_told_their_display_are_listed() {
        let mut board = Board::default();
        let tablet = screen(1752, 2800, 90);
        assert!(board.set_screen("tab", tablet.clone()));
        assert!(!board.set_screen("tab", tablet));
        let rows = board.rows([linked("tab", Some(Route::Cable)), linked("phone", None)]);
        assert_eq!(
            rows,
            vec![PointerRow {
                key: "tab".into(),
                name: "tab name".into(),
                route: "cable",
                width: 876,
                height: 1400,
                rotation: 90,
                size_mm: None,
                corners: None,
                cutouts: Vec::new(),
                folds: Vec::new(),
            }]
        );
    }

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
        board.set_screen("tab", screen(2800, 1752, 0));
        board.forget("tab");
        assert_eq!(board.place("tab"), None);
        assert_eq!(board.display("tab"), None);
        assert_eq!(Route::word(Some(Route::Bluetooth)), "bluetooth");
    }
}
