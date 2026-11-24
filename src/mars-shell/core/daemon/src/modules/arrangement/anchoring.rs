use super::chains;
use super::device_places::{Anchor, Beside, DeviceKey, Places, Side};
use super::geometry::{self, Point, Rect, SHARED_EDGE_SHARE, Size, TOUCH_SLACK};
use super::identity::ScreenId;
use super::layout::Layout;
use super::pointers::Physical;

const SMALLEST_SIDE_PX: f64 = 1.0;
const LARGEST_SIDE_PX: f64 = 100_000.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Placed {
    pub key: DeviceKey,
    pub rect: Rect,
    pub beside: Beside,
    pub root: ScreenId,
}

#[derive(Clone, Debug)]
struct Neighbour {
    beside: Beside,
    rect: Rect,
    root: ScreenId,
}

impl Neighbour {
    fn of_device(device: &Placed) -> Neighbour {
        Neighbour {
            beside: Beside::Device(device.key.clone()),
            rect: device.rect,
            root: device.root.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ShownDevice {
    pub key: DeviceKey,
    pub logical: Size,
    pub physical: Option<Physical>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Density {
    pub screen: ScreenId,
    pub px_per_mm: f64,
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "rounded and clamped to a side an i32 holds first"
)]
fn side_px(millimetres: f64, px_per_mm: f64) -> i32 {
    (millimetres * px_per_mm)
        .round()
        .clamp(SMALLEST_SIDE_PX, LARGEST_SIDE_PX) as i32
}

impl ShownDevice {
    #[must_use]
    pub(super) fn size_beside(&self, screen: &ScreenId, densities: &[Density]) -> Size {
        let density = densities.iter().find(|density| density.screen == *screen);
        match (self.physical, density) {
            (Some(physical), Some(density)) => Size {
                width: side_px(physical.width_mm, density.px_per_mm),
                height: side_px(physical.height_mm, density.px_per_mm),
            },
            _ => self.logical,
        }
    }
}

struct Touch {
    side: Side,
    shared: i32,
    enough: bool,
}

fn touch(device: Rect, neighbour: Rect) -> Option<Touch> {
    let rows_shared = device.bottom().min(neighbour.bottom()) - device.at.y.max(neighbour.at.y);
    let columns_shared = device.right().min(neighbour.right()) - device.at.x.max(neighbour.at.x);
    let shorter_height = device.size.height.min(neighbour.size.height);
    let shorter_width = device.size.width.min(neighbour.size.width);
    let (side, shared, shorter) = if rows_shared > 0 && device.at.x == neighbour.right() {
        (Side::Right, rows_shared, shorter_height)
    } else if rows_shared > 0 && device.right() == neighbour.at.x {
        (Side::Left, rows_shared, shorter_height)
    } else if columns_shared > 0 && device.at.y == neighbour.bottom() {
        (Side::Bottom, columns_shared, shorter_width)
    } else if columns_shared > 0 && device.bottom() == neighbour.at.y {
        (Side::Top, columns_shared, shorter_width)
    } else {
        return None;
    };
    Some(Touch {
        side,
        shared,
        enough: f64::from(shared) + TOUCH_SLACK >= f64::from(shorter) * SHARED_EDGE_SHARE,
    })
}

impl Anchor {
    #[must_use]
    fn rect_beside(&self, neighbour: Rect, size: Size) -> Rect {
        let at = match self.side {
            Side::Right => Point {
                x: neighbour.right(),
                y: neighbour.at.y + self.along,
            },
            Side::Left => Point {
                x: neighbour.at.x - size.width,
                y: neighbour.at.y + self.along,
            },
            Side::Bottom => Point {
                x: neighbour.at.x + self.along,
                y: neighbour.bottom(),
            },
            Side::Top => Point {
                x: neighbour.at.x + self.along,
                y: neighbour.at.y - size.height,
            },
        };
        Rect { at, size }
    }
}

fn shares_rows(a: Rect, b: Rect) -> bool {
    a.bottom().min(b.bottom()) > a.at.y.max(b.at.y)
}

fn lit_screens(layout: &Layout) -> Vec<Neighbour> {
    layout
        .ordered()
        .into_iter()
        .filter(|(_, screen)| screen.use_as.arranged())
        .map(|(id, screen)| Neighbour {
            beside: Beside::Screen(id.clone()),
            rect: screen.rect(),
            root: id.clone(),
        })
        .collect()
}

fn main_of(layout: &Layout, screens: &[Neighbour]) -> Option<Neighbour> {
    let (main_id, _) = layout.main()?;
    screens
        .iter()
        .find(|screen| screen.root == *main_id)
        .cloned()
}

fn screens_and_devices<'a>(
    layout: &Layout,
    placed: impl IntoIterator<Item = &'a Placed>,
) -> Vec<Neighbour> {
    let mut neighbours = lit_screens(layout);
    neighbours.extend(placed.into_iter().map(Neighbour::of_device));
    neighbours
}

fn rects_of(neighbours: &[Neighbour]) -> Vec<Rect> {
    neighbours.iter().map(|neighbour| neighbour.rect).collect()
}

fn anchor_of(rect: Rect, neighbours: &[Neighbour]) -> Option<Anchor> {
    let mut best: Option<(&Neighbour, Touch)> = None;
    for neighbour in neighbours {
        let Some(touch) = touch(rect, neighbour.rect).filter(|touch| touch.enough) else {
            continue;
        };
        if best
            .as_ref()
            .is_none_or(|(_, held)| touch.shared > held.shared)
        {
            best = Some((neighbour, touch));
        }
    }
    let (neighbour, touch) = best?;
    let along = match touch.side {
        Side::Left | Side::Right => rect.at.y - neighbour.rect.at.y,
        Side::Top | Side::Bottom => rect.at.x - neighbour.rect.at.x,
    };
    Some(Anchor {
        beside: neighbour.beside.clone(),
        side: touch.side,
        along,
    })
}

fn settled(wanted: Rect, against: Rect, magnets: &[Rect]) -> Rect {
    let overlaps = magnets.iter().any(|other| wanted.overlaps(*other));
    let holds_on = touch(wanted, against).is_some_and(|touch| touch.enough);
    if !overlaps && holds_on {
        return wanted;
    }
    Rect {
        at: geometry::snap(wanted.size, wanted.at, magnets),
        size: wanted.size,
    }
}

fn rightmost<'a>(neighbours: impl Iterator<Item = &'a Neighbour>) -> Option<&'a Neighbour> {
    neighbours.reduce(|a, b| {
        if b.rect.right() > a.rect.right() {
            b
        } else {
            a
        }
    })
}

struct Waiting<'a> {
    key: &'a DeviceKey,
    device: &'a ShownDevice,
    anchor: Anchor,
}

struct Board<'a> {
    screens: Vec<Neighbour>,
    main: Neighbour,
    densities: &'a [Density],
    placed: Vec<Placed>,
}

impl Board<'_> {
    fn is_placed(&self, beside: &Beside) -> bool {
        match beside {
            Beside::Screen(_) => true,
            Beside::Device(key) => self.placed.iter().any(|device| device.key == *key),
        }
    }

    fn against(&self, beside: &Beside) -> Neighbour {
        let held = match beside {
            Beside::Screen(_) => self
                .screens
                .iter()
                .find(|screen| screen.beside == *beside)
                .cloned(),
            Beside::Device(key) => self
                .placed
                .iter()
                .find(|device| device.key == *key)
                .map(Neighbour::of_device),
        };
        held.unwrap_or_else(|| self.main.clone())
    }

    fn place(&mut self, waiting: &Waiting<'_>) {
        let against = self.against(&waiting.anchor.beside);
        let size = waiting.device.size_beside(&against.root, self.densities);
        let wanted = waiting.anchor.rect_beside(against.rect, size);
        let mut magnets = rects_of(&self.screens);
        magnets.extend(self.placed.iter().map(|device| device.rect));
        let rect = settled(wanted, against.rect, &magnets);
        let held_by = if rect == wanted {
            against
        } else {
            self.touched_most(rect).unwrap_or(against)
        };
        self.placed.push(Placed {
            key: waiting.key.clone(),
            rect,
            beside: held_by.beside,
            root: held_by.root,
        });
    }

    fn touched_most(&self, rect: Rect) -> Option<Neighbour> {
        let mut neighbours = self.screens.clone();
        neighbours.extend(self.placed.iter().map(Neighbour::of_device));
        let anchor = anchor_of(rect, &neighbours)?;
        neighbours
            .into_iter()
            .find(|neighbour| neighbour.beside == anchor.beside)
    }

    fn place_level<'w>(&mut self, waiting: Vec<Waiting<'w>>) -> Vec<Waiting<'w>> {
        let (mut ready, mut rest): (Vec<Waiting<'w>>, Vec<Waiting<'w>>) = waiting
            .into_iter()
            .partition(|waiting| self.is_placed(&waiting.anchor.beside));
        if ready.is_empty() {
            let in_loop = rest
                .iter()
                .position(|waiting| {
                    rest.iter()
                        .any(|parent| waiting.anchor.beside == Beside::Device(parent.key.clone()))
                })
                .unwrap_or(0);
            let mut looped = rest.remove(in_loop);
            looped.anchor.beside = self.main.beside.clone();
            ready.push(looped);
        }
        for waiting in &ready {
            self.place(waiting);
        }
        rest
    }
}

#[must_use]
pub(super) fn placed(
    layout: &Layout,
    shown: &[ShownDevice],
    places: &Places,
    densities: &[Density],
) -> Vec<Placed> {
    let screens = lit_screens(layout);
    let Some(main) = main_of(layout, &screens) else {
        return Vec::new();
    };
    let mut waiting: Vec<Waiting<'_>> = places
        .iter()
        .filter_map(|(key, place)| {
            let device = shown.iter().find(|device| device.key == *key)?;
            let anchor = chains::resolved(&place.anchor, places, shown).unwrap_or_else(|| Anchor {
                beside: main.beside.clone(),
                ..place.anchor.clone()
            });
            Some(Waiting {
                key,
                device,
                anchor,
            })
        })
        .collect();
    let mut board = Board {
        screens,
        main,
        densities,
        placed: Vec::new(),
    };
    while !waiting.is_empty() {
        waiting = board.place_level(waiting);
    }
    board.placed
}

#[must_use]
pub(super) fn first_anchor(
    layout: &Layout,
    device: &ShownDevice,
    placed: &[Placed],
    densities: &[Density],
) -> Option<Anchor> {
    let main = main_of(layout, &lit_screens(layout))?;
    let neighbours = screens_and_devices(layout, placed);
    let in_row = |neighbour: &&Neighbour| shares_rows(neighbour.rect, main.rect);
    let right_is_free = |neighbour: &&Neighbour| {
        !neighbours.iter().any(|other| {
            touch(other.rect, neighbour.rect).is_some_and(|touch| touch.side == Side::Right)
        })
    };
    let against = rightmost(neighbours.iter().filter(in_row).filter(right_is_free))
        .or_else(|| rightmost(neighbours.iter().filter(in_row)))?;
    let size = device.size_beside(&against.root, densities);
    let wanted = Rect {
        at: Point {
            x: against.rect.right(),
            y: against.rect.bottom() - size.height,
        },
        size,
    };
    let landed = settled(wanted, against.rect, &rects_of(&neighbours));
    anchor_of(landed, &neighbours)
}

#[must_use]
pub(super) fn dropped_anchor(
    layout: &Layout,
    size: Size,
    dropped_at: Point,
    others: &[&Placed],
) -> Option<Anchor> {
    let neighbours = screens_and_devices(layout, others.iter().copied());
    let landed = Rect {
        at: geometry::snap(size, dropped_at, &rects_of(&neighbours)),
        size,
    };
    anchor_of(landed, &neighbours)
}
