#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    fn right(&self) -> i32 {
        self.x + self.width
    }

    fn bottom(&self) -> i32 {
        self.y + self.height
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
    Above,
    Below,
}

impl Side {
    #[must_use]
    pub fn is_horizontal(self) -> bool {
        matches!(self, Side::Left | Side::Right)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edge {
    pub side: Side,
    pub across: i32,
    pub from: i32,
    pub to: i32,
}

impl Edge {
    #[must_use]
    pub fn laptop_side(&self) -> i32 {
        match self.side {
            Side::Right | Side::Below => self.across - 1,
            Side::Left | Side::Above => self.across,
        }
    }

    #[must_use]
    pub fn portal_line(&self) -> (i32, i32, i32, i32) {
        if self.side.is_horizontal() {
            (self.across, self.from, self.across, self.to)
        } else {
            (self.from, self.across, self.to, self.across)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stretch {
    pub device: String,
    pub edge: Edge,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Barrier {
    pub id: u32,
    pub edge: Edge,
    pub stretches: Vec<Stretch>,
}

impl Barrier {
    #[must_use]
    pub fn entry(&self, cursor: (f64, f64)) -> Option<(&Stretch, (f64, f64))> {
        let along = if self.edge.side.is_horizontal() {
            cursor.1
        } else {
            cursor.0
        };
        let distance = |stretch: &Stretch| {
            let (from, to) = (f64::from(stretch.edge.from), f64::from(stretch.edge.to));
            (from - along).max(along - to).max(0.0)
        };
        let stretch = self
            .stretches
            .iter()
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
        let clamped = along.clamp(f64::from(stretch.edge.from), f64::from(stretch.edge.to));
        let cursor = if self.edge.side.is_horizontal() {
            (cursor.0, clamped)
        } else {
            (clamped, cursor.1)
        };
        Some((stretch, cursor))
    }

    pub fn devices(&self) -> impl Iterator<Item = &str> {
        self.stretches.iter().map(|stretch| stretch.device.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blocked {
    pub device: String,
    pub side: Side,
    pub screen: Rect,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub barriers: Vec<Barrier>,
    pub blocked: Vec<Blocked>,
}

const SIDES: [Side; 4] = [Side::Right, Side::Left, Side::Below, Side::Above];

fn overlap(start_a: i32, end_a: i32, start_b: i32, end_b: i32) -> Option<(i32, i32)> {
    let start = start_a.max(start_b);
    let end = end_a.min(end_b);
    (end > start).then_some((start, end - 1))
}

#[must_use]
pub fn whole_side(zone: &Rect, side: Side) -> Edge {
    let (across, from, to) = match side {
        Side::Right => (zone.right(), zone.y, zone.bottom() - 1),
        Side::Left => (zone.x, zone.y, zone.bottom() - 1),
        Side::Below => (zone.bottom(), zone.x, zone.right() - 1),
        Side::Above => (zone.y, zone.x, zone.right() - 1),
    };
    Edge {
        side,
        across,
        from,
        to,
    }
}

fn faces(zone: &Rect, side: Side, other: &Rect) -> bool {
    let (meets, start, end, other_start, other_end) = match side {
        Side::Right => (
            other.x == zone.right(),
            zone.y,
            zone.bottom(),
            other.y,
            other.bottom(),
        ),
        Side::Left => (
            other.right() == zone.x,
            zone.y,
            zone.bottom(),
            other.y,
            other.bottom(),
        ),
        Side::Below => (
            other.y == zone.bottom(),
            zone.x,
            zone.right(),
            other.x,
            other.right(),
        ),
        Side::Above => (
            other.bottom() == zone.y,
            zone.x,
            zone.right(),
            other.x,
            other.right(),
        ),
    };
    meets && start < other_end && other_start < end
}

#[must_use]
pub fn touching(zone: &Rect, device: &Rect) -> Option<Edge> {
    let side = SIDES.into_iter().find(|side| faces(zone, *side, device))?;
    let line = whole_side(zone, side);
    let (from, to) = if side.is_horizontal() {
        overlap(zone.y, zone.bottom(), device.y, device.bottom())?
    } else {
        overlap(zone.x, zone.right(), device.x, device.right())?
    };
    Some(Edge { from, to, ..line })
}

#[must_use]
pub fn barriers<'a>(zones: &[Rect], places: impl IntoIterator<Item = (&'a str, Rect)>) -> Plan {
    let places: Vec<(&str, Rect)> = places.into_iter().collect();
    let mut plan = Plan::default();
    for (index, zone) in zones.iter().enumerate() {
        for side in SIDES {
            let stretches: Vec<Stretch> = places
                .iter()
                .filter_map(|(device, place)| {
                    touching(zone, place)
                        .filter(|edge| edge.side == side)
                        .map(|edge| Stretch {
                            device: (*device).to_owned(),
                            edge,
                        })
                })
                .collect();
            if stretches.is_empty() {
                continue;
            }
            let shared = zones
                .iter()
                .enumerate()
                .any(|(other, screen)| other != index && faces(zone, side, screen));
            if shared {
                plan.blocked
                    .extend(stretches.into_iter().map(|stretch| Blocked {
                        device: stretch.device,
                        side,
                        screen: *zone,
                    }));
                continue;
            }
            let id = u32::try_from(plan.barriers.len() + 1).unwrap_or(u32::MAX);
            plan.barriers.push(Barrier {
                id,
                edge: whole_side(zone, side),
                stretches,
            });
        }
    }
    plan
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Valid,
    Partial,
    Invalid,
}

fn against(screen: &Rect, (x1, y1, x2, y2): (i32, i32, i32, i32)) -> Verdict {
    let (left, top) = (screen.x, screen.y);
    let (right, bottom) = (screen.x + screen.width - 1, screen.y + screen.height - 1);
    let (across, start, end, near, far, first, last) = if x1 == x2 {
        (x1, y1, y2, left, right, top, bottom)
    } else {
        (y1, x1, x2, top, bottom, left, right)
    };
    if across != near && across != far + 1 {
        return Verdict::Invalid;
    }
    if start == first && end == last {
        return Verdict::Valid;
    }
    if (first..=last).contains(&start) || (first..=last).contains(&end) {
        Verdict::Partial
    } else {
        Verdict::Invalid
    }
}

#[must_use]
pub fn valid_for_hyprland(screens: &[Rect], line: (i32, i32, i32, i32)) -> bool {
    let (x1, y1, x2, y2) = line;
    if (x1 != x2 && y1 != y2) || (x1 == x2 && y1 == y2) {
        return false;
    }
    let line = (x1.min(x2), y1.min(y2), x1.max(x2), y1.max(y2));
    let verdicts: Vec<Verdict> = screens.iter().map(|screen| against(screen, line)).collect();
    let valid = verdicts.iter().filter(|v| **v == Verdict::Valid).count();
    valid == 1 && !verdicts.contains(&Verdict::Partial)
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

    #[test]
    fn a_tablet_on_the_right_gets_the_shared_part_of_the_right_edge() {
        let tablet = Rect {
            x: 1800,
            y: 249,
            width: 1400,
            height: 876,
        };
        let edge = touching(&LAPTOP, &tablet).expect("touches");
        assert_eq!(
            edge,
            Edge {
                side: Side::Right,
                across: 1800,
                from: 249,
                to: 1124
            }
        );
        assert_eq!(edge.portal_line(), (1800, 249, 1800, 1124));
        assert_eq!(edge.laptop_side(), 1799);
    }

    #[test]
    fn a_portrait_tablet_taller_than_the_screen_shares_only_the_screen_height() {
        let tablet = Rect {
            x: -876,
            y: -100,
            width: 876,
            height: 1400,
        };
        let edge = touching(&LAPTOP, &tablet).expect("touches");
        assert_eq!(
            (edge.side, edge.across, edge.from, edge.to),
            (Side::Left, 0, 0, 1124)
        );
        assert_eq!(edge.laptop_side(), 0);
    }

    #[test]
    fn above_and_below_run_along_x() {
        let phone = Rect {
            x: 700,
            y: 1125,
            width: 384,
            height: 832,
        };
        let edge = touching(&LAPTOP, &phone).expect("touches");
        assert_eq!(edge.portal_line(), (700, 1125, 1083, 1125));
        assert_eq!(edge.laptop_side(), 1124);
    }

    #[test]
    fn corners_and_gaps_make_no_barrier() {
        let corner = Rect {
            x: 1800,
            y: 1125,
            width: 100,
            height: 100,
        };
        let apart = Rect {
            x: 1801,
            y: 0,
            width: 100,
            height: 100,
        };
        assert_eq!(touching(&LAPTOP, &corner), None);
        assert_eq!(touching(&LAPTOP, &apart), None);
    }

    #[test]
    fn a_tablet_on_the_left_arms_the_whole_left_side_as_hyprland_wants() {
        let tablet = Rect {
            x: -1400,
            y: 249,
            width: 1400,
            height: 876,
        };
        let plan = barriers(&[LAPTOP], [("tab", tablet)]);
        assert!(plan.blocked.is_empty());
        let [barrier] = plan.barriers.as_slice() else {
            panic!("one barrier, got {plan:?}");
        };
        assert_eq!(barrier.id, 1);
        assert_eq!(barrier.edge.portal_line(), (0, 0, 0, 1124));
        assert!(valid_for_hyprland(&[LAPTOP], barrier.edge.portal_line()));
        assert!(!valid_for_hyprland(&[LAPTOP], (0, 249, 0, 1124)));
        assert_eq!(barrier.stretches[0].edge.from, 249);
        assert_eq!(barrier.stretches[0].edge.to, 1124);
    }

    #[test]
    fn hyprland_refuses_slanted_empty_and_shared_lines() {
        let right = Rect { x: 1800, ..LAPTOP };
        assert!(!valid_for_hyprland(&[LAPTOP], (0, 0, 10, 10)));
        assert!(!valid_for_hyprland(&[LAPTOP], (0, 5, 0, 5)));
        assert!(valid_for_hyprland(&[LAPTOP], (0, 1124, 0, 0)));
        assert!(!valid_for_hyprland(&[LAPTOP, right], (1800, 0, 1800, 1124)));
        assert!(!valid_for_hyprland(&[LAPTOP], (1801, 0, 1801, 1124)));
        assert!(!valid_for_hyprland(&[], (0, 0, 0, 1124)));
    }

    #[test]
    fn every_whole_side_is_valid_for_hyprland() {
        for side in SIDES {
            assert!(valid_for_hyprland(
                &[LAPTOP],
                whole_side(&LAPTOP, side).portal_line()
            ));
        }
        assert_eq!(
            whole_side(&LAPTOP, Side::Right).portal_line(),
            (1800, 0, 1800, 1124)
        );
        assert_eq!(
            whole_side(&LAPTOP, Side::Below).portal_line(),
            (0, 1125, 1799, 1125)
        );
    }

    #[test]
    fn two_devices_on_one_side_share_one_barrier_and_the_cursor_picks_between_them() {
        let tablet = Rect {
            x: 1800,
            y: 0,
            width: 700,
            height: 438,
        };
        let phone = Rect {
            x: 1800,
            y: 700,
            width: 384,
            height: 832,
        };
        let plan = barriers(&[LAPTOP], [("tab", tablet), ("phone", phone)]);
        let [barrier] = plan.barriers.as_slice() else {
            panic!("one barrier, got {plan:?}");
        };
        assert_eq!(barrier.devices().collect::<Vec<_>>(), ["tab", "phone"]);
        let (stretch, at) = barrier.entry((1799.0, 100.0)).expect("an entry");
        assert_eq!((stretch.device.as_str(), at), ("tab", (1799.0, 100.0)));
        let (stretch, at) = barrier.entry((1799.0, 900.0)).expect("an entry");
        assert_eq!((stretch.device.as_str(), at), ("phone", (1799.0, 900.0)));
        let (stretch, at) = barrier.entry((1799.0, 500.0)).expect("an entry");
        assert_eq!((stretch.device.as_str(), at), ("tab", (1799.0, 437.0)));
        let (stretch, at) = barrier.entry((1799.0, 650.0)).expect("an entry");
        assert_eq!((stretch.device.as_str(), at), ("phone", (1799.0, 700.0)));
    }

    #[test]
    fn an_entry_off_the_device_is_clamped_onto_it() {
        let phone = Rect {
            x: 700,
            y: 1125,
            width: 384,
            height: 832,
        };
        let plan = barriers(&[LAPTOP], [("phone", phone)]);
        let barrier = &plan.barriers[0];
        assert_eq!(barrier.edge.portal_line(), (0, 1125, 1799, 1125));
        let (_, at) = barrier.entry((100.0, 1124.0)).expect("an entry");
        assert_eq!(at, (700.0, 1124.0));
        let (_, at) = barrier.entry((1700.0, 1124.0)).expect("an entry");
        assert_eq!(at, (1083.0, 1124.0));
    }

    #[test]
    fn a_side_another_screen_touches_is_never_armed() {
        let monitor = Rect {
            x: 1800,
            y: -1000,
            width: 1920,
            height: 1080,
        };
        let tablet = Rect {
            x: 1800,
            y: 80,
            width: 1400,
            height: 876,
        };
        let plan = barriers(&[LAPTOP, monitor], [("tab", tablet)]);
        assert!(!valid_for_hyprland(
            &[LAPTOP, monitor],
            whole_side(&LAPTOP, Side::Right).portal_line()
        ));
        assert_eq!(
            plan.blocked,
            [Blocked {
                device: "tab".into(),
                side: Side::Right,
                screen: LAPTOP,
            }]
        );
        let [barrier] = plan.barriers.as_slice() else {
            panic!("one barrier, got {plan:?}");
        };
        assert_eq!(barrier.edge.side, Side::Below);
        assert_eq!(barrier.edge.portal_line(), (1800, 80, 3719, 80));
        assert!(valid_for_hyprland(
            &[LAPTOP, monitor],
            barrier.edge.portal_line()
        ));
    }

    #[test]
    fn barriers_are_numbered_from_one_per_screen_and_side() {
        let left = Rect {
            x: -876,
            y: 0,
            width: 876,
            height: 1400,
        };
        let right = Rect {
            x: 1800,
            y: 0,
            width: 1400,
            height: 876,
        };
        let plan = barriers(&[LAPTOP], [("left", left), ("right", right)]);
        let ids: Vec<(u32, Side)> = plan.barriers.iter().map(|b| (b.id, b.edge.side)).collect();
        assert_eq!(ids, [(1, Side::Right), (2, Side::Left)]);
    }
}
