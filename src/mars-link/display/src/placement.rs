use mars_link_pointer::Rect;

const MOST_PUSHES: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Away {
    Right,
    Left,
    Down,
    Up,
}

#[must_use]
pub fn position(
    place: Option<Rect>,
    size: (i32, i32),
    screens: &[Rect],
    devices: &[Rect],
) -> (i32, i32) {
    let (width, height) = size;
    let Some(place) = place else {
        let obstacles: Vec<Rect> = screens.iter().chain(devices).copied().collect();
        let free = pushed_clear(beside_rightmost(screens, size), Away::Right, &obstacles);
        return (free.x, free.y);
    };
    let Some(anchor) = nearest(place, screens) else {
        return (place.x, place.y);
    };
    let away = away_from(anchor, place);
    let start = match away {
        Away::Right | Away::Down => Rect {
            width,
            height,
            ..place
        },
        Away::Left => Rect {
            x: place.x + place.width - width,
            y: place.y,
            width,
            height,
        },
        Away::Up => Rect {
            x: place.x,
            y: place.y + place.height - height,
            width,
            height,
        },
    };
    let clear_of_screens = pushed_clear(start, away, screens);
    if clear_of_screens == start {
        return (start.x, start.y);
    }
    let obstacles: Vec<Rect> = screens.iter().chain(devices).copied().collect();
    let free = pushed_clear(clear_of_screens, away, &obstacles);
    (free.x, free.y)
}

fn beside_rightmost(screens: &[Rect], (width, height): (i32, i32)) -> Rect {
    let (x, y) = screens
        .iter()
        .max_by_key(|screen| screen.x + screen.width)
        .map_or((0, 0), |screen| (screen.x + screen.width, screen.y));
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn gap(from: Rect, to: Rect) -> i64 {
    let across = i64::from(
        (to.x - (from.x + from.width))
            .max(from.x - (to.x + to.width))
            .max(0),
    );
    let down = i64::from(
        (to.y - (from.y + from.height))
            .max(from.y - (to.y + to.height))
            .max(0),
    );
    across * across + down * down
}

fn nearest(place: Rect, screens: &[Rect]) -> Option<Rect> {
    screens
        .iter()
        .copied()
        .min_by_key(|&screen| gap(screen, place))
}

fn away_from(anchor: Rect, place: Rect) -> Away {
    let right = place.x - (anchor.x + anchor.width);
    let left = anchor.x - (place.x + place.width);
    let down = place.y - (anchor.y + anchor.height);
    let up = anchor.y - (place.y + place.height);
    [
        (right, Away::Right),
        (left, Away::Left),
        (down, Away::Down),
        (up, Away::Up),
    ]
    .into_iter()
    .max_by_key(|&(distance, _)| distance)
    .map_or(Away::Right, |(_, away)| away)
}

fn pushed_clear(mut rect: Rect, away: Away, screens: &[Rect]) -> Rect {
    for _ in 0..MOST_PUSHES {
        let Some(blocker) = screens.iter().find(|screen| rect.overlaps(screen)) else {
            return rect;
        };
        match away {
            Away::Right => rect.x = blocker.x + blocker.width,
            Away::Left => rect.x = blocker.x - rect.width,
            Away::Down => rect.y = blocker.y + blocker.height,
            Away::Up => rect.y = blocker.y - rect.height,
        }
    }
    rect
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAPTOP: Rect = Rect {
        x: 0,
        y: 0,
        width: 1800,
        height: 1125,
    };

    fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn unplaced_goes_right_of_the_rightmost_screen() {
        let monitor = rect(1800, -200, 2560, 1440);
        assert_eq!(
            position(None, (1400, 876), &[LAPTOP, monitor], &[]),
            (4360, -200)
        );
        assert_eq!(position(None, (1400, 876), &[], &[]), (0, 0));
    }

    #[test]
    fn unplaced_steps_past_devices_placed_right_of_the_screens() {
        let phone = rect(1800, 0, 400, 800);
        let tablet = rect(2200, 100, 1400, 876);
        let below = rect(1800, 1125, 400, 800);
        assert_eq!(
            position(None, (1400, 876), &[LAPTOP], &[below, tablet, phone]),
            (3600, 0)
        );
    }

    #[test]
    fn placed_on_the_right_keeps_its_top_left() {
        let place = rect(1800, 200, 1200, 750);
        assert_eq!(
            position(Some(place), (1400, 876), &[LAPTOP], &[]),
            (1800, 200)
        );
    }

    #[test]
    fn placed_on_the_left_keeps_its_right_edge_against_the_screen() {
        let place = rect(-1200, 100, 1200, 750);
        assert_eq!(
            position(Some(place), (1400, 876), &[LAPTOP], &[]),
            (-1400, 100)
        );
    }

    #[test]
    fn placed_above_keeps_its_bottom_edge_against_the_screen() {
        let place = rect(300, -750, 1200, 750);
        assert_eq!(
            position(Some(place), (1400, 876), &[LAPTOP], &[]),
            (300, -876)
        );
    }

    #[test]
    fn a_larger_screen_is_pushed_past_whatever_it_would_cover() {
        let monitor = rect(1800, 600, 1920, 1080);
        let place = rect(1800, -100, 1200, 700);
        let (x, y) = position(Some(place), (1400, 876), &[LAPTOP, monitor], &[]);
        let shown = rect(x, y, 1400, 876);
        assert!(
            !shown.overlaps(&LAPTOP) && !shown.overlaps(&monitor),
            "{shown:?}"
        );
    }

    #[test]
    fn a_screen_pushed_off_its_place_never_lands_on_a_device_chained_beyond_it() {
        let monitor = rect(1800, 600, 1920, 1080);
        let place = rect(1800, -100, 1200, 700);
        let phone = rect(3720, 0, 400, 820);
        let (x, y) = position(Some(place), (1400, 876), &[LAPTOP, monitor], &[phone]);
        let shown = rect(x, y, 1400, 876);
        assert!(
            !shown.overlaps(&LAPTOP) && !shown.overlaps(&monitor) && !shown.overlaps(&phone),
            "{shown:?}"
        );
    }

    #[test]
    fn a_screen_that_fits_its_place_keeps_it_even_if_it_grows_over_a_chained_device() {
        let place = rect(1800, 249, 1400, 876);
        let phone = rect(3200, 300, 400, 800);
        assert_eq!(
            position(Some(place), (1500, 1000), &[LAPTOP], &[phone]),
            (1800, 249)
        );
    }
}
