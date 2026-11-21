use super::anchoring::{Density, Placed, ShownDevice, dropped_anchor, first_anchor, placed};
use super::device_places::{Anchor, DeviceKey, DevicePlace, Places, Side};
use super::geometry::{Point, Rect, Size};
use super::identity::ScreenId;
use super::layout::Layout;
use super::output::{Mode, Resolution};
use super::pointers::Physical;
use super::screen::{Colour, Depth, Rotation, Screen, Use, Workspaces};

const LANDSCAPE: Size = Size {
    width: 1400,
    height: 876,
};
const PORTRAIT: Size = Size {
    width: 876,
    height: 1400,
};
const PHONE: Size = Size {
    width: 412,
    height: 915,
};

fn screen(connector: &str, use_as: Use, at: Point, logical: Size) -> Screen {
    Screen {
        connector: connector.into(),
        use_as,
        at,
        scale: 1.0,
        mode: Mode {
            resolution: Resolution {
                width: u32::try_from(logical.width).unwrap(),
                height: u32::try_from(logical.height).unwrap(),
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

fn key(text: &str) -> DeviceKey {
    DeviceKey(text.into())
}

fn shown(device: &str, logical: Size) -> ShownDevice {
    ShownDevice {
        key: key(device),
        logical,
        physical: None,
    }
}

fn panel_over_monitor() -> Layout {
    let mut layout = Layout::default();
    let panel = Size {
        width: 1800,
        height: 1125,
    };
    let monitor = Size {
        width: 2560,
        height: 1440,
    };
    layout.screens.insert(
        id("panel"),
        screen("eDP-1", Use::Main, Point::default(), panel),
    );
    layout.screens.insert(
        id("monitor"),
        screen("DP-1", Use::Extend, Point { x: 0, y: 1125 }, monitor),
    );
    layout
}

fn monitor_left_of_panel() -> Layout {
    let mut layout = panel_over_monitor();
    layout.screens.get_mut(&id("monitor")).unwrap().at = Point::default();
    layout.screens.get_mut(&id("panel")).unwrap().at = Point { x: 2560, y: 315 };
    layout
}

fn beside(screen: &str, side: Side, along: i32) -> DevicePlace {
    DevicePlace {
        name: "Tablet".into(),
        anchor: Anchor {
            beside: id(screen),
            side,
            along,
        },
        pointer: true,
    }
}

fn tablet_right_of_the_panel() -> Places {
    [(key("tablet"), beside("panel", Side::Right, 100))]
        .into_iter()
        .collect()
}

fn only(placed: &[Placed]) -> &Placed {
    assert_eq!(placed.len(), 1, "{placed:?}");
    &placed[0]
}

fn screen_rects(layout: &Layout) -> Vec<Rect> {
    layout
        .screens
        .values()
        .filter(|screen| screen.use_as.arranged())
        .map(Screen::rect)
        .collect()
}

fn sits_well(device: Rect, layout: &Layout, others: &[Rect]) {
    let screens = screen_rects(layout);
    assert!(
        !screens
            .iter()
            .chain(others)
            .any(|other| device.overlaps(*other)),
        "{device:?} overlaps"
    );
    assert!(
        screens
            .iter()
            .any(|other| device.shares_an_edge_with(*other)),
        "{device:?} touches no screen"
    );
}

#[test]
fn a_device_sits_where_its_anchor_says() {
    let layout = panel_over_monitor();
    let devices = [shown("tablet", LANDSCAPE)];
    let device = only(&placed(
        &layout,
        &devices,
        &tablet_right_of_the_panel(),
        &[],
    ))
    .clone();
    assert_eq!(device.rect.at, Point { x: 1800, y: 100 });
    assert_eq!(device.rect.size, LANDSCAPE);
    assert_eq!(device.beside, id("panel"));
}

#[test]
fn moving_the_screen_carries_the_device_with_it() {
    let mut layout = panel_over_monitor();
    layout.screens.get_mut(&id("panel")).unwrap().at = Point { x: 760, y: 0 };
    let devices = [shown("tablet", LANDSCAPE)];
    let device = only(&placed(
        &layout,
        &devices,
        &tablet_right_of_the_panel(),
        &[],
    ))
    .clone();
    assert_eq!(device.rect.at, Point { x: 2560, y: 100 });
}

#[test]
fn a_turned_device_keeps_its_anchor_and_moves_only_while_it_would_overlap() {
    let layout = panel_over_monitor();
    let places = tablet_right_of_the_panel();
    let turned = only(&placed(&layout, &[shown("tablet", PORTRAIT)], &places, &[])).clone();
    assert_ne!(turned.rect.at, Point { x: 1800, y: 100 });
    assert_eq!(turned.rect.size, PORTRAIT);
    sits_well(turned.rect, &layout, &[]);
    assert_eq!(places, tablet_right_of_the_panel());

    let mut alone = layout.clone();
    alone.screens.remove(&id("monitor"));
    let turned_alone = only(&placed(&alone, &[shown("tablet", PORTRAIT)], &places, &[])).clone();
    assert_eq!(turned_alone.rect.at, Point { x: 1800, y: 100 });

    let back = only(&placed(
        &layout,
        &[shown("tablet", LANDSCAPE)],
        &places,
        &[],
    ))
    .clone();
    assert_eq!(back.rect.at, Point { x: 1800, y: 100 });
}

#[test]
fn a_device_beside_a_screen_that_is_off_sits_beside_the_main_one_for_now() {
    let mut layout = monitor_left_of_panel();
    let places: Places = [(key("tablet"), beside("monitor", Side::Left, 200))]
        .into_iter()
        .collect();
    layout.screens.get_mut(&id("monitor")).unwrap().use_as = Use::Off;
    let device = only(&placed(
        &layout,
        &[shown("tablet", LANDSCAPE)],
        &places,
        &[],
    ))
    .clone();
    assert_eq!(
        device.rect.at,
        Point {
            x: 2560 - 1400,
            y: 315 + 200
        }
    );
    assert_eq!(device.beside, id("panel"));
    assert_eq!(
        places.get(&key("tablet")).unwrap().anchor.beside,
        id("monitor")
    );
}

#[test]
fn a_new_device_goes_right_of_the_rightmost_free_edge_with_bottoms_level() {
    let layout = monitor_left_of_panel();
    let anchor = first_anchor(&layout, &shown("tablet", LANDSCAPE), &[], &[]).unwrap();
    assert_eq!(anchor, beside("panel", Side::Right, 1125 - 876).anchor);

    let tablet = Rect {
        at: Point {
            x: 4360,
            y: 1440 - 876,
        },
        size: LANDSCAPE,
    };
    let phone = first_anchor(&layout, &shown("phone", PHONE), &[tablet], &[]).unwrap();
    let mut places: Places = [(key("tablet"), beside("panel", Side::Right, 1125 - 876))]
        .into_iter()
        .collect();
    let mut phone_place = beside("panel", Side::Right, 0);
    phone_place.anchor = phone;
    places.put_last(key("phone"), phone_place);
    let devices = [shown("tablet", LANDSCAPE), shown("phone", PHONE)];
    let both = placed(&layout, &devices, &places, &[]);
    assert_eq!(both[0].rect, tablet);
    sits_well(both[1].rect, &layout, &[tablet]);
}

#[test]
fn devices_never_overlap_and_the_last_one_placed_keeps_its_spot() {
    let layout = panel_over_monitor();
    let tablet = only(&placed(
        &layout,
        &[shown("tablet", LANDSCAPE)],
        &tablet_right_of_the_panel(),
        &[],
    ))
    .rect;
    let dropped = dropped_anchor(&layout, PHONE, Point { x: 1850, y: 200 }, &[tablet]).unwrap();
    let mut places = tablet_right_of_the_panel();
    places.put_first(
        key("phone"),
        DevicePlace {
            name: "Phone".into(),
            anchor: dropped,
            pointer: true,
        },
    );
    let devices = [shown("tablet", LANDSCAPE), shown("phone", PHONE)];
    let both = placed(&layout, &devices, &places, &[]);
    assert_eq!(both[0].key, key("phone"));
    sits_well(both[0].rect, &layout, &[tablet]);
    sits_well(both[1].rect, &layout, &[both[0].rect]);
    assert_eq!(both[1].rect, tablet);
}

#[test]
fn a_device_that_knows_its_millimetres_is_drawn_at_the_screens_density() {
    let layout = panel_over_monitor();
    let mut tablet = shown("tablet", LANDSCAPE);
    tablet.physical = Some(Physical {
        width_mm: 267.0,
        height_mm: 167.0,
    });
    let panel_density = Density {
        screen: id("panel"),
        px_per_mm: 6.0,
    };
    let places = tablet_right_of_the_panel();
    let device = only(&placed(
        &layout,
        &[tablet.clone()],
        &places,
        &[panel_density],
    ))
    .clone();
    assert_eq!(
        device.rect.size,
        Size {
            width: 1602,
            height: 1002
        }
    );
    assert_eq!(device.rect.at, Point { x: 1800, y: 100 });
    let unknown_density = only(&placed(&layout, &[tablet], &places, &[])).clone();
    assert_eq!(unknown_density.rect.size, LANDSCAPE);
}
