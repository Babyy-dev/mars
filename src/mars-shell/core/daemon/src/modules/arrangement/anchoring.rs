use super::device_places::{Anchor, DeviceKey, Places, Side};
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
    pub beside: ScreenId,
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

struct Lit<'a> {
    id: &'a ScreenId,
    rect: Rect,
}

struct Touch {
    side: Side,
    shared: i32,
    enough: bool,
}

fn touch(device: Rect, screen: Rect) -> Option<Touch> {
    let rows_shared = device.bottom().min(screen.bottom()) - device.at.y.max(screen.at.y);
    let columns_shared = device.right().min(screen.right()) - device.at.x.max(screen.at.x);
    let shorter_height = device.size.height.min(screen.size.height);
    let shorter_width = device.size.width.min(screen.size.width);
    let (side, shared, shorter) = if rows_shared > 0 && device.at.x == screen.right() {
        (Side::Right, rows_shared, shorter_height)
    } else if rows_shared > 0 && device.right() == screen.at.x {
        (Side::Left, rows_shared, shorter_height)
    } else if columns_shared > 0 && device.at.y == screen.bottom() {
        (Side::Bottom, columns_shared, shorter_width)
    } else if columns_shared > 0 && device.bottom() == screen.at.y {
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
    fn rect_beside(&self, screen: Rect, size: Size) -> Rect {
        let at = match self.side {
            Side::Right => Point {
                x: screen.right(),
                y: screen.at.y + self.along,
            },
            Side::Left => Point {
                x: screen.at.x - size.width,
                y: screen.at.y + self.along,
            },
            Side::Bottom => Point {
                x: screen.at.x + self.along,
                y: screen.bottom(),
            },
            Side::Top => Point {
                x: screen.at.x + self.along,
                y: screen.at.y - size.height,
            },
        };
        Rect { at, size }
    }
}

fn lit_screens(layout: &Layout) -> Vec<Lit<'_>> {
    layout
        .ordered()
        .into_iter()
        .filter(|(_, screen)| screen.use_as.arranged())
        .map(|(id, screen)| Lit {
            id,
            rect: screen.rect(),
        })
        .collect()
}

fn rects_of(screens: &[Lit<'_>]) -> Vec<Rect> {
    screens.iter().map(|lit| lit.rect).collect()
}

fn anchor_of(rect: Rect, screens: &[Lit<'_>]) -> Option<Anchor> {
    let mut best: Option<(&Lit<'_>, Touch)> = None;
    for lit in screens {
        let Some(touch) = touch(rect, lit.rect).filter(|touch| touch.enough) else {
            continue;
        };
        if best
            .as_ref()
            .is_none_or(|(_, held)| touch.shared > held.shared)
        {
            best = Some((lit, touch));
        }
    }
    let (lit, touch) = best?;
    let along = match touch.side {
        Side::Left | Side::Right => rect.at.y - lit.rect.at.y,
        Side::Top | Side::Bottom => rect.at.x - lit.rect.at.x,
    };
    Some(Anchor {
        beside: lit.id.clone(),
        side: touch.side,
        along,
    })
}

fn settled(wanted: Rect, against: Rect, screens: &[Lit<'_>], taken: &[Rect]) -> Rect {
    let screen_rects = rects_of(screens);
    let overlaps = screen_rects
        .iter()
        .chain(taken)
        .any(|other| wanted.overlaps(*other));
    let holds_on = touch(wanted, against).is_some_and(|touch| touch.enough);
    if !overlaps && holds_on {
        return wanted;
    }
    Rect {
        at: geometry::snap(wanted.size, wanted.at, &screen_rects, taken),
        size: wanted.size,
    }
}

fn rightmost<'a, 'b>(screens: impl Iterator<Item = &'b Lit<'a>>) -> Option<&'b Lit<'a>> {
    screens.reduce(|a, b| {
        if b.rect.right() > a.rect.right() {
            b
        } else {
            a
        }
    })
}

#[must_use]
pub(super) fn placed(
    layout: &Layout,
    shown: &[ShownDevice],
    places: &Places,
    densities: &[Density],
) -> Vec<Placed> {
    let screens = lit_screens(layout);
    let main_id = layout.main().map(|(id, _)| id);
    let Some(main) = screens.iter().find(|lit| Some(lit.id) == main_id) else {
        return Vec::new();
    };
    let mut placed: Vec<Placed> = Vec::new();
    for (key, place) in places.iter() {
        let Some(device) = shown.iter().find(|device| device.key == *key) else {
            continue;
        };
        let against = screens
            .iter()
            .find(|lit| *lit.id == place.anchor.beside)
            .unwrap_or(main);
        let size = device.size_beside(against.id, densities);
        let wanted = place.anchor.rect_beside(against.rect, size);
        let taken: Vec<Rect> = placed.iter().map(|device| device.rect).collect();
        let rect = settled(wanted, against.rect, &screens, &taken);
        let beside = anchor_of(rect, &screens).map_or_else(|| against.id.clone(), |a| a.beside);
        placed.push(Placed {
            key: key.clone(),
            rect,
            beside,
        });
    }
    placed
}

#[must_use]
pub(super) fn first_anchor(
    layout: &Layout,
    device: &ShownDevice,
    taken: &[Rect],
    densities: &[Density],
) -> Option<Anchor> {
    let screens = lit_screens(layout);
    let screen_rects = rects_of(&screens);
    let right_is_free = |lit: &&Lit<'_>| {
        !screen_rects
            .iter()
            .chain(taken)
            .any(|other| touch(*other, lit.rect).is_some_and(|touch| touch.side == Side::Right))
    };
    let against =
        rightmost(screens.iter().filter(right_is_free)).or_else(|| rightmost(screens.iter()))?;
    let size = device.size_beside(against.id, densities);
    let wanted = Rect {
        at: Point {
            x: against.rect.right(),
            y: against.rect.bottom() - size.height,
        },
        size,
    };
    anchor_of(settled(wanted, against.rect, &screens, taken), &screens)
}

#[must_use]
pub(super) fn dropped_anchor(
    layout: &Layout,
    size: Size,
    dropped_at: Point,
    taken: &[Rect],
) -> Option<Anchor> {
    let screens = lit_screens(layout);
    let landed = Rect {
        at: geometry::snap(size, dropped_at, &rects_of(&screens), taken),
        size,
    };
    anchor_of(landed, &screens)
}
