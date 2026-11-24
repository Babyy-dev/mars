use super::anchoring::{Density, Placed, ShownDevice, dropped_anchor, first_anchor, placed};
use super::chains::with_descendants;
use super::device_places::{Anchor, Beside, DeviceKey, DevicePlace, Places, Side};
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

fn on_screen(screen: &str) -> Beside {
    Beside::Screen(id(screen))
}

fn on_device(device: &str) -> Beside {
    Beside::Device(key(device))
}

fn beside(screen: &str, side: Side, along: i32) -> DevicePlace {
    beside_thing(on_screen(screen), side, along)
}

fn beside_thing(beside: Beside, side: Side, along: i32) -> DevicePlace {
    DevicePlace {
        name: "Tablet".into(),
        anchor: Anchor {
            beside,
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
            .chain(others)
            .any(|other| device.shares_an_edge_with(*other)),
        "{device:?} touches nothing"
    );
}

fn rect_of(placed: &[Placed], device: &str) -> Rect {
    placed
        .iter()
        .find(|placed| placed.key == key(device))
        .unwrap()
        .rect
}

fn at(x: i32, y: i32, size: Size) -> Rect {
    Rect {
        at: Point { x, y },
        size,
    }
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
    assert_eq!(device.beside, on_screen("panel"));
    assert_eq!(device.root, id("panel"));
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
    assert_eq!(device.beside, on_screen("panel"));
    assert_eq!(
        places.get(&key("tablet")).unwrap().anchor.beside,
        on_screen("monitor")
    );
}

#[test]
fn a_new_device_goes_right_of_the_rightmost_thing_in_the_main_screens_row_with_bottoms_level() {
    let layout = monitor_left_of_panel();
    let anchor = first_anchor(&layout, &shown("tablet", LANDSCAPE), &[], &[]).unwrap();
    assert_eq!(anchor, beside("panel", Side::Right, 1125 - 876).anchor);

    let places: Places = [(key("tablet"), beside("panel", Side::Right, 1125 - 876))]
        .into_iter()
        .collect();
    let tablet = placed(&layout, &[shown("tablet", LANDSCAPE)], &places, &[]);
    let phone = first_anchor(&layout, &shown("phone", PHONE), &tablet, &[]).unwrap();
    assert_eq!(
        phone,
        beside_thing(on_device("tablet"), Side::Right, 876 - 915).anchor
    );

    let below = panel_over_monitor();
    let anchor = first_anchor(&below, &shown("tablet", LANDSCAPE), &[], &[]).unwrap();
    assert_eq!(anchor, beside("panel", Side::Right, 1125 - 876).anchor);
}

#[test]
fn devices_never_overlap_and_the_last_one_placed_keeps_its_spot() {
    let layout = panel_over_monitor();
    let tablet = placed(
        &layout,
        &[shown("tablet", LANDSCAPE)],
        &tablet_right_of_the_panel(),
        &[],
    );
    let tablet_rect = only(&tablet).rect;
    let tablet_placed: Vec<&Placed> = tablet.iter().collect();
    let dropped =
        dropped_anchor(&layout, PHONE, Point { x: 1850, y: 200 }, &tablet_placed).unwrap();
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
    let phone = rect_of(&both, "phone");
    sits_well(phone, &layout, &[tablet_rect]);
    sits_well(rect_of(&both, "tablet"), &layout, &[phone]);
    assert_eq!(rect_of(&both, "tablet"), tablet_rect);
}

fn phone_tablet_laptop() -> Places {
    [
        (
            key("phone"),
            beside_thing(on_device("tablet"), Side::Left, 0),
        ),
        (key("tablet"), beside("panel", Side::Left, 100)),
    ]
    .into_iter()
    .collect()
}

#[test]
fn a_device_sits_against_another_device_whatever_the_file_order() {
    let layout = panel_over_monitor();
    let devices = [shown("tablet", LANDSCAPE), shown("phone", PHONE)];
    let chain = placed(&layout, &devices, &phone_tablet_laptop(), &[]);
    assert_eq!(chain[0].key, key("tablet"));
    assert_eq!(chain[0].rect, at(-1400, 100, LANDSCAPE));
    assert_eq!(chain[1].rect, at(-1400 - 412, 100, PHONE));
    assert_eq!(chain[1].beside, on_device("tablet"));
    assert_eq!(chain[1].root, id("panel"));
}

#[test]
fn moving_the_screen_or_the_parent_carries_the_whole_chain() {
    let mut layout = panel_over_monitor();
    layout.screens.get_mut(&id("panel")).unwrap().at = Point { x: 300, y: 50 };
    let devices = [shown("tablet", LANDSCAPE), shown("phone", PHONE)];
    let mut places = phone_tablet_laptop();
    let chain = placed(&layout, &devices, &places, &[]);
    assert_eq!(rect_of(&chain, "tablet"), at(300 - 1400, 150, LANDSCAPE));
    assert_eq!(rect_of(&chain, "phone"), at(300 - 1400 - 412, 150, PHONE));

    places.get_mut(&key("tablet")).unwrap().anchor = beside("panel", Side::Top, -1000).anchor;
    let chain = placed(&layout, &devices, &places, &[]);
    assert_eq!(rect_of(&chain, "tablet"), at(-700, 50 - 876, LANDSCAPE));
    assert_eq!(rect_of(&chain, "phone"), at(-700 - 412, 50 - 876, PHONE));
}

#[test]
fn a_device_whose_parent_is_away_takes_the_parents_anchor_without_rewriting_it() {
    let layout = panel_over_monitor();
    let places = phone_tablet_laptop();
    let phone = only(&placed(&layout, &[shown("phone", PHONE)], &places, &[])).clone();
    assert_eq!(phone.rect, at(-412, 100, PHONE));
    assert_eq!(phone.beside, on_screen("panel"));
    assert_eq!(places, phone_tablet_laptop());

    let mut deeper = phone_tablet_laptop();
    deeper.put_last(key("watch"), beside_thing(on_device("phone"), Side::Top, 0));
    let watch_size = Size {
        width: 200,
        height: 240,
    };
    let devices = [shown("watch", watch_size)];
    let watch = only(&placed(&layout, &devices, &deeper, &[])).clone();
    assert_eq!(watch.rect, at(-200, 100, watch_size));
    assert_eq!(watch.beside, on_screen("panel"));
}

#[test]
fn a_device_pushed_off_its_parent_hangs_on_what_it_touches_now() {
    let layout = panel_over_monitor();
    let places: Places = [
        (
            key("phone"),
            beside_thing(on_device("tablet"), Side::Left, 0),
        ),
        (key("tablet"), beside("panel", Side::Right, 100)),
    ]
    .into_iter()
    .collect();
    let devices = [shown("tablet", LANDSCAPE), shown("phone", PHONE)];
    let chain = placed(&layout, &devices, &places, &[]);
    let phone = chain
        .iter()
        .find(|device| device.key == key("phone"))
        .unwrap();
    let held_by = match &phone.beside {
        Beside::Device(parent) => rect_of(&chain, &parent.0),
        Beside::Screen(screen) => layout.screens[screen].rect(),
    };
    sits_well(phone.rect, &layout, &[rect_of(&chain, "tablet")]);
    assert!(phone.rect.shares_an_edge_with(held_by), "{phone:?}");
}

#[test]
fn a_loop_written_by_hand_is_placed_beside_the_main_screen() {
    let layout = panel_over_monitor();
    let looped: Places = [
        (
            key("phone"),
            beside_thing(on_device("tablet"), Side::Left, 0),
        ),
        (
            key("tablet"),
            beside_thing(on_device("phone"), Side::Right, 0),
        ),
    ]
    .into_iter()
    .collect();
    let devices = [shown("tablet", LANDSCAPE), shown("phone", PHONE)];
    let both = placed(&layout, &devices, &looped, &[]);
    assert_eq!(both.len(), 2);
    assert_eq!(both[0].key, key("phone"));
    assert_eq!(both[0].beside, on_screen("panel"));
    sits_well(both[1].rect, &layout, &[both[0].rect]);
    let away = placed(&layout, &[shown("tablet", LANDSCAPE)], &looped, &[]);
    assert_eq!(only(&away).beside, on_screen("panel"));
}

#[test]
fn a_drop_against_a_device_anchors_on_it_and_never_on_its_own_descendants() {
    let layout = panel_over_monitor();
    let devices = [shown("tablet", LANDSCAPE), shown("phone", PHONE)];
    let chain = placed(&layout, &devices, &phone_tablet_laptop(), &[]);
    let tablet: Vec<&Placed> = chain.iter().filter(|d| d.key == key("tablet")).collect();
    let dropped = dropped_anchor(&layout, PHONE, Point { x: -1400, y: 1000 }, &tablet).unwrap();
    assert_eq!(dropped.beside, on_device("tablet"));
    assert_eq!(dropped.side, Side::Bottom);

    let family = with_descendants(&chain[0].key, &chain);
    assert_eq!(family, vec![&key("tablet"), &key("phone")]);
    let others: Vec<&Placed> = chain
        .iter()
        .filter(|device| !family.contains(&&device.key))
        .collect();
    let beside_the_phone = Point {
        x: -1400 - 412 - 1400,
        y: 100,
    };
    let tablet_again = dropped_anchor(&layout, LANDSCAPE, beside_the_phone, &others).unwrap();
    assert_eq!(tablet_again.beside, on_screen("panel"));
}

#[test]
fn a_chain_is_sized_at_the_density_of_the_screen_at_its_root() {
    let layout = panel_over_monitor();
    let mut phone = shown("phone", PHONE);
    phone.physical = Some(Physical {
        width_mm: 70.0,
        height_mm: 150.0,
    });
    let densities = [
        Density {
            screen: id("panel"),
            px_per_mm: 6.0,
        },
        Density {
            screen: id("monitor"),
            px_per_mm: 4.0,
        },
    ];
    let devices = [shown("tablet", LANDSCAPE), phone];
    let chain = placed(&layout, &devices, &phone_tablet_laptop(), &densities);
    assert_eq!(
        rect_of(&chain, "phone").size,
        Size {
            width: 420,
            height: 900
        }
    );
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
