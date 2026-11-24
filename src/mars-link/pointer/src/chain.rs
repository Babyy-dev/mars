use crate::edges::Edge;
use crate::edges::Rect;
use crate::edges::Side;
use crate::edges::touching;
use crate::edges::whole_side;

pub const SHARED_EDGE_SHARE: f64 = 0.2;
const SHARE_SLACK_LAYOUT_PX: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    pub place: Rect,
    pub output: Rect,
}

fn span(rect: &Rect, side: Side) -> (f64, f64) {
    if side.is_horizontal() {
        (f64::from(rect.y), f64::from(rect.height))
    } else {
        (f64::from(rect.x), f64::from(rect.width))
    }
}

fn mapped(along: f64, from: &Rect, onto: &Rect, side: Side) -> f64 {
    let (from_start, from_length) = span(from, side);
    let (onto_start, onto_length) = span(onto, side);
    if from_length <= 0.0 {
        return onto_start;
    }
    onto_start + (along - from_start) * onto_length / from_length
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped into the output's own i32 span first"
)]
fn whole(value: f64, lowest: i32, highest: i32) -> i32 {
    value.clamp(f64::from(lowest), f64::from(highest)) as i32
}

impl Shown {
    #[must_use]
    pub fn along_to_output(&self, side: Side, along: f64) -> f64 {
        mapped(along, &self.place, &self.output, side)
    }

    #[must_use]
    pub fn along_to_place(&self, side: Side, along: f64) -> f64 {
        mapped(along, &self.output, &self.place, side)
    }

    #[must_use]
    pub fn edge_on_output(&self, edge: Edge) -> Edge {
        let line = whole_side(&self.output, edge.side);
        let start = self
            .along_to_output(edge.side, f64::from(edge.from))
            .floor();
        let end = self
            .along_to_output(edge.side, f64::from(edge.to) + 1.0)
            .ceil()
            - 1.0;
        let from = whole(start, line.from, line.to);
        let to = whole(end, from, line.to);
        Edge { from, to, ..line }
    }
}

#[must_use]
pub fn neighbour(rect: &Rect, other: &Rect) -> Option<Edge> {
    let edge = touching(rect, other)?;
    let shared = f64::from(edge.to - edge.from + 1);
    let shorter = if edge.side.is_horizontal() {
        rect.height.min(other.height)
    } else {
        rect.width.min(other.width)
    };
    (shared + SHARE_SLACK_LAYOUT_PX >= f64::from(shorter) * SHARED_EDGE_SHARE).then_some(edge)
}

#[must_use]
pub(crate) fn holds(edge: &Edge, along: f64) -> bool {
    along >= f64::from(edge.from) && along < f64::from(edge.to) + 1.0
}

#[must_use]
pub(crate) fn point(side: Side, along: f64) -> (f64, f64) {
    if side.is_horizontal() {
        (0.0, along)
    } else {
        (along, 0.0)
    }
}

#[must_use]
pub(crate) fn along(side: Side, cursor: (f64, f64)) -> f64 {
    if side.is_horizontal() {
        cursor.1
    } else {
        cursor.0
    }
}

#[must_use]
pub(crate) fn facing(place: &Rect, side: Side) -> i32 {
    match side {
        Side::Right => place.x,
        Side::Left => place.right(),
        Side::Below => place.y,
        Side::Above => place.bottom(),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Past {
    Laptop((f64, f64)),
    Device(String),
    Wall,
}

#[derive(Debug, Default)]
pub struct World<'a> {
    pub screens: &'a [Rect],
    pub shown: Vec<(&'a str, Shown)>,
    pub devices: Vec<(&'a str, Rect)>,
}

impl World<'_> {
    fn lit(&self) -> impl Iterator<Item = &Shown> {
        self.shown
            .iter()
            .map(|(_, shown)| shown)
            .filter(|shown| self.screens.contains(&shown.output))
    }

    #[must_use]
    pub fn past(&self, place: &Rect, side: Side, along: f64) -> Past {
        let at = |edge: &Edge| edge.side == side && holds(edge, along);
        for screen in self.screens {
            if let Some(edge) = touching(screen, place)
                .filter(|edge| edge.side == side.opposite() && holds(edge, along))
            {
                return Past::Laptop(edge.landing(point(side, along)));
            }
        }
        for shown in self.lit() {
            if neighbour(place, &shown.place).is_some_and(|edge| at(&edge)) {
                let line = whole_side(&shown.output, side.opposite());
                let on_output = shown.along_to_output(side, along);
                return Past::Laptop(line.landing(point(side, on_output)));
            }
        }
        self.devices
            .iter()
            .filter(|(_, other)| neighbour(place, other).is_some_and(|edge| at(&edge)))
            .map(|(device, _)| *device)
            .min()
            .map_or(Past::Wall, |device| Past::Device(device.to_owned()))
    }

    #[must_use]
    pub fn way_home(&self, place: &Rect) -> bool {
        let mut seen: Vec<&str> = Vec::new();
        let mut next = vec![*place];
        while let Some(place) = next.pop() {
            let on_a_screen = self
                .screens
                .iter()
                .any(|screen| touching(screen, &place).is_some());
            let beside_an_output = self
                .lit()
                .any(|shown| neighbour(&place, &shown.place).is_some());
            if on_a_screen || beside_an_output {
                return true;
            }
            for (device, other) in &self.devices {
                if !seen.contains(device) && neighbour(&place, other).is_some() {
                    seen.push(device);
                    next.push(*other);
                }
            }
        }
        false
    }

    #[must_use]
    pub fn output_under(&self, place: &Rect, edge: &Edge) -> Option<Shown> {
        if facing(place, edge.side) == edge.across {
            return None;
        }
        self.shown.iter().map(|(_, shown)| *shown).find(|shown| {
            let line = whole_side(&shown.output, edge.side);
            line.across == edge.across
                && line.from <= edge.from
                && edge.to <= line.to
                && neighbour(&shown.place, place).is_some_and(|met| met.side == edge.side)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn neighbours_share_at_least_a_fifth_of_the_shorter_side() {
        let tablet = rect(1800, 0, 1400, 876);
        let beside = rect(3200, 600, 384, 832);
        let corner = rect(3200, 800, 384, 832);
        let edge = neighbour(&tablet, &beside).expect("neighbours");
        assert_eq!(
            (edge.side, edge.across, edge.from, edge.to),
            (Side::Right, 3200, 600, 875)
        );
        assert_eq!(neighbour(&tablet, &corner), None);
        assert!(touching(&tablet, &corner).is_some());
        assert!(holds(&edge, 875.9));
        assert!(!holds(&edge, 876.0));
    }

    #[test]
    fn a_stretch_on_the_placed_side_maps_onto_the_output_side_in_proportion() {
        let shown = Shown {
            place: rect(1800, 0, 1400, 876),
            output: rect(1800, 0, 1400, 1000),
        };
        let edge = Edge {
            side: Side::Right,
            across: 3200,
            from: 438,
            to: 875,
        };
        assert_eq!(
            shown.edge_on_output(edge),
            Edge {
                side: Side::Right,
                across: 3200,
                from: 500,
                to: 999,
            }
        );
        assert!((shown.along_to_output(Side::Right, 438.0) - 500.0).abs() < 1e-9);
        assert!((shown.along_to_place(Side::Right, 500.0) - 438.0).abs() < 1e-9);
        let wider = Shown {
            place: rect(1800, 0, 1400, 876),
            output: rect(1800, 0, 1600, 876),
        };
        let below = Edge {
            side: Side::Below,
            across: 876,
            from: 1800,
            to: 2499,
        };
        assert_eq!(
            wider.edge_on_output(below),
            Edge {
                side: Side::Below,
                across: 876,
                from: 1800,
                to: 2599,
            }
        );
    }
}
