use std::collections::BTreeMap;

use super::geometry::{self, Point, Rect, Size};
use super::identity::ScreenId;
use super::screen::{Screen, Use};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LayoutError {
    UnknownThing,
    LastScreen,
    NotInThePicture,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Layout {
    pub screens: BTreeMap<ScreenId, Screen>,
}

impl Layout {
    #[must_use]
    pub(super) fn ordered(&self) -> Vec<(&ScreenId, &Screen)> {
        let mut screens: Vec<(&ScreenId, &Screen)> = self.screens.iter().collect();
        screens.sort_by(|(_, a), (_, b)| {
            b.internal()
                .cmp(&a.internal())
                .then(a.connector.cmp(&b.connector))
        });
        screens
    }

    #[must_use]
    pub(super) fn main(&self) -> Option<(&ScreenId, &Screen)> {
        self.screens
            .iter()
            .find(|(_, screen)| screen.use_as == Use::Main)
    }

    pub(super) fn screen_mut(&mut self, id: &ScreenId) -> Result<&mut Screen, LayoutError> {
        self.screens.get_mut(id).ok_or(LayoutError::UnknownThing)
    }

    fn screen(&self, id: &ScreenId) -> Result<&Screen, LayoutError> {
        self.screens.get(id).ok_or(LayoutError::UnknownThing)
    }

    fn use_of(&self, id: &ScreenId) -> Result<Use, LayoutError> {
        self.screen(id).map(|screen| screen.use_as)
    }

    pub(super) fn place(&mut self, id: &ScreenId, at: Point) -> Result<(), LayoutError> {
        let screen = self.screen_mut(id)?;
        if !screen.use_as.arranged() {
            return Err(LayoutError::NotInThePicture);
        }
        screen.at = at;
        self.settle(Some(id));
        Ok(())
    }

    pub(super) fn make_main(&mut self, id: &ScreenId) -> Result<(), LayoutError> {
        let current = self.use_of(id)?;
        if current == Use::Main {
            return Ok(());
        }
        if !current.arranged() {
            self.screen_mut(id)?.use_as = Use::Extend;
            self.put_beside(id)?;
        }
        for (other, screen) in &mut self.screens {
            screen.use_as = match (other == id, screen.use_as) {
                (true, _) => Use::Main,
                (false, Use::Main) => Use::Extend,
                (false, kept) => kept,
            };
        }
        self.settle(Some(id));
        Ok(())
    }

    pub(super) fn set_use(&mut self, id: &ScreenId, wanted: Use) -> Result<(), LayoutError> {
        let current = self.use_of(id)?;
        if current == wanted {
            return Ok(());
        }
        if wanted == Use::Main {
            return self.make_main(id);
        }
        if current == Use::Main {
            self.hand_main_on(id)?;
        }
        self.screen_mut(id)?.use_as = wanted;
        if wanted == Use::Extend && !current.arranged() {
            self.put_beside(id)?;
        }
        let main = self.main().map(|(main, _)| main.clone());
        self.settle(main.as_ref());
        Ok(())
    }

    fn hand_main_on(&mut self, from: &ScreenId) -> Result<(), LayoutError> {
        let main_at = self.screen(from)?.at;
        let others = || {
            self.ordered()
                .into_iter()
                .filter(move |(id, _)| *id != from)
        };
        let (next, was) = others()
            .find(|(_, screen)| screen.use_as == Use::Extend)
            .or_else(|| others().find(|(_, screen)| screen.use_as == Use::Mirror))
            .map(|(id, screen)| (id.clone(), screen.use_as))
            .ok_or(LayoutError::LastScreen)?;
        let successor = self.screen_mut(&next)?;
        successor.use_as = Use::Main;
        if was == Use::Mirror {
            successor.at = main_at;
        }
        self.screen_mut(from)?.use_as = Use::Extend;
        Ok(())
    }

    fn arranged_rects(&self, leaving_out: Option<&ScreenId>) -> Vec<Rect> {
        self.ordered()
            .into_iter()
            .filter(|(id, screen)| screen.use_as.arranged() && Some(*id) != leaving_out)
            .map(|(_, screen)| screen.rect())
            .collect()
    }

    fn beside_the_rest(&self, leaving_out: &ScreenId, size: Size) -> Point {
        let rightmost = self
            .arranged_rects(Some(leaving_out))
            .into_iter()
            .reduce(|a, b| if a.right() > b.right() { a } else { b });
        match rightmost {
            Some(rightmost) => Point {
                x: rightmost.right(),
                y: rightmost.bottom() - size.height,
            },
            None => Point::default(),
        }
    }

    fn put_beside(&mut self, id: &ScreenId) -> Result<(), LayoutError> {
        let at = self.beside_the_rest(id, self.screen(id)?.logical_size());
        self.screen_mut(id)?.at = at;
        Ok(())
    }

    pub(super) fn insert_beside(&mut self, id: ScreenId, mut screen: Screen) {
        screen.at = self.beside_the_rest(&id, screen.logical_size());
        self.screens.insert(id, screen);
    }

    pub(super) fn settle(&mut self, fixed: Option<&ScreenId>) {
        let arranged: Vec<ScreenId> = self
            .ordered()
            .into_iter()
            .filter(|(_, screen)| screen.use_as.arranged())
            .map(|(id, _)| id.clone())
            .collect();
        let Some(first) = fixed
            .filter(|fixed| arranged.contains(fixed))
            .or_else(|| arranged.first())
            .cloned()
        else {
            return;
        };
        let rest: Vec<ScreenId> = arranged.into_iter().filter(|id| *id != first).collect();
        let rect_of = |id: &ScreenId| self.screens[id].rect();
        let rest_rects: Vec<Rect> = rest.iter().map(rect_of).collect();
        let landed: BTreeMap<ScreenId, Point> = rest
            .into_iter()
            .zip(geometry::settled(rect_of(&first), &rest_rects))
            .collect();
        for (id, screen) in &mut self.screens {
            if let Some(at) = landed.get(id) {
                screen.at = *at;
            }
        }
        self.shift_origin();
    }

    pub(super) fn shift_origin(&mut self) {
        let origin = geometry::origin_of(&self.arranged_rects(None));
        for screen in self.screens.values_mut() {
            if screen.use_as.arranged() {
                screen.at.x -= origin.x;
                screen.at.y -= origin.y;
            }
        }
    }

    pub(super) fn with_one_main(&mut self) {
        let first_used_as = |wanted: Use| {
            self.ordered()
                .into_iter()
                .find(|(_, screen)| screen.use_as == wanted)
                .map(|(id, _)| id.clone())
        };
        let main = [Use::Main, Use::Extend, Use::Mirror, Use::Off]
            .into_iter()
            .find_map(first_used_as);
        for (id, screen) in &mut self.screens {
            if Some(id) == main.as_ref() {
                screen.use_as = Use::Main;
            } else if screen.use_as == Use::Main {
                screen.use_as = Use::Extend;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::arrangement::output::{Mode, Resolution};
    use crate::modules::arrangement::screen::{Colour, Depth, Rotation, Workspaces};

    fn screen(connector: &str, use_as: Use, pixels: (u32, u32), scale: f64) -> Screen {
        Screen {
            connector: connector.into(),
            use_as,
            at: Point::default(),
            scale,
            mode: Mode {
                resolution: Resolution {
                    width: pixels.0,
                    height: pixels.1,
                },
                rate: 60.0,
            },
            rotation: Rotation::Upright,
            smooth: false,
            colour: Colour::Vivid,
            depth: Depth::Eight,
            hdr: false,
            profile: None,
            workspaces: Workspaces::Any,
        }
    }

    fn id(text: &str) -> ScreenId {
        ScreenId(text.into())
    }

    fn desk() -> Layout {
        let mut layout = Layout::default();
        layout
            .screens
            .insert(id("panel"), screen("eDP-1", Use::Main, (2880, 1800), 1.6));
        let mut monitor = screen("DP-1", Use::Extend, (3840, 2160), 1.5);
        monitor.at = Point { x: 1800, y: 0 };
        layout.screens.insert(id("monitor"), monitor);
        layout
    }

    fn use_of(layout: &Layout, which: &str) -> Use {
        layout.screens[&id(which)].use_as
    }

    #[test]
    fn a_dropped_screen_stays_and_the_origin_moves_to_the_top_left() {
        let mut layout = desk();
        layout
            .place(&id("monitor"), Point { x: -2560, y: -315 })
            .unwrap();
        assert_eq!(layout.screens[&id("monitor")].at, Point { x: 0, y: 0 });
        assert_eq!(layout.screens[&id("panel")].at, Point { x: 2560, y: 315 });
    }

    #[test]
    fn a_dropped_screen_pushes_the_overlapped_one_aside() {
        let mut layout = desk();
        layout
            .place(&id("monitor"), Point { x: 300, y: 0 })
            .unwrap();
        let panel = layout.screens[&id("panel")].rect();
        let monitor = layout.screens[&id("monitor")].rect();
        assert!(!panel.overlaps(monitor));
        assert!(panel.shares_an_edge_with(monitor));
        assert_eq!(
            monitor.size,
            Size {
                width: 2560,
                height: 1440
            }
        );
    }

    #[test]
    fn the_old_main_becomes_extended() {
        let mut layout = desk();
        layout.make_main(&id("monitor")).unwrap();
        assert_eq!(use_of(&layout, "monitor"), Use::Main);
        assert_eq!(use_of(&layout, "panel"), Use::Extend);
    }

    #[test]
    fn mirroring_the_main_hands_main_to_the_other_screen() {
        let mut layout = desk();
        layout.set_use(&id("panel"), Use::Mirror).unwrap();
        assert_eq!(use_of(&layout, "monitor"), Use::Main);
        assert_eq!(use_of(&layout, "panel"), Use::Mirror);
        assert_eq!(layout.screens[&id("monitor")].at, Point::default());
    }

    #[test]
    fn the_last_lit_screen_cannot_go_dark_or_mirror() {
        let mut layout = desk();
        layout.set_use(&id("monitor"), Use::Off).unwrap();
        assert_eq!(
            layout.set_use(&id("panel"), Use::Off),
            Err(LayoutError::LastScreen)
        );
        assert_eq!(
            layout.set_use(&id("panel"), Use::Mirror),
            Err(LayoutError::LastScreen)
        );
        assert_eq!(use_of(&layout, "panel"), Use::Main);
    }

    #[test]
    fn turning_off_the_main_lights_up_its_mirror_in_its_place() {
        let mut layout = desk();
        layout.set_use(&id("monitor"), Use::Mirror).unwrap();
        layout.set_use(&id("panel"), Use::Off).unwrap();
        assert_eq!(use_of(&layout, "monitor"), Use::Main);
        assert_eq!(layout.screens[&id("monitor")].at, Point::default());
    }

    #[test]
    fn a_lit_screen_goes_right_of_the_others_with_bottoms_level() {
        let mut layout = desk();
        layout.set_use(&id("monitor"), Use::Off).unwrap();
        layout.set_use(&id("monitor"), Use::Extend).unwrap();
        let panel = layout.screens[&id("panel")].rect();
        let monitor = layout.screens[&id("monitor")].rect();
        assert_eq!(monitor.at.x, panel.right());
        assert_eq!(monitor.bottom(), panel.bottom());
        assert_eq!(layout.screens[&id("monitor")].at.y, 0);
    }

    #[test]
    fn a_layout_without_a_main_gets_one() {
        let mut layout = desk();
        layout.screens.get_mut(&id("panel")).unwrap().use_as = Use::Off;
        layout.screens.get_mut(&id("monitor")).unwrap().use_as = Use::Mirror;
        layout.with_one_main();
        assert_eq!(use_of(&layout, "monitor"), Use::Main);
    }
}
