use serde_json::Value;

use crate::util::py;

use crate::modules::hypr::monitor::Monitor;

const FINGERS: i32 = 3;
const TRAVEL_BEFORE_PICKING_AXIS: f64 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OptionKind {
    Int,
    Float,
    Bool,
}

impl OptionKind {
    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            OptionKind::Int => "int",
            OptionKind::Float => "float",
            OptionKind::Bool => "bool",
        }
    }
}

pub(super) trait Hyprland {
    fn option(&mut self, name: &str, kind: OptionKind) -> Option<Value>;
    fn query(&mut self, what: &str) -> Option<Value>;
    fn touchpad_off(&mut self) -> bool {
        false
    }
    fn modifier_held(&mut self) -> bool {
        false
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Phase {
    #[default]
    PickingAxis,
    Rejected,
    Following,
}

#[derive(Debug, Default)]
struct SwipeOptions {
    distance: f64,
    invert: bool,
    create_new: bool,
    direction_lock: bool,
    direction_lock_threshold: f64,
}

impl SwipeOptions {
    fn read(hyprland: &mut dyn Hyprland) -> SwipeOptions {
        let mut option = |name: &str, kind: OptionKind| {
            hyprland.option(&format!("gestures:workspace_swipe_{name}"), kind)
        };
        SwipeOptions {
            distance: py::number(option("distance", OptionKind::Int).as_ref(), 300.0).max(1.0),
            invert: py::flag(option("invert", OptionKind::Bool).as_ref(), true),
            create_new: py::flag(option("create_new", OptionKind::Bool).as_ref(), true),
            direction_lock: py::flag(option("direction_lock", OptionKind::Bool).as_ref(), true),
            direction_lock_threshold: py::number(
                option("direction_lock_threshold", OptionKind::Int).as_ref(),
                10.0,
            ),
        }
    }
}

#[derive(Debug, Default)]
struct Neighbours {
    left: i64,
    right: i64,
    begin_windows: i64,
}

#[derive(Debug, Default)]
pub(super) struct Track {
    phase: Phase,
    total_x: f64,
    total_y: f64,
    delta: f64,
    direction: i32,
    options: SwipeOptions,
    pub begin_id: i64,
    neighbours: Neighbours,
}

fn array(value: Option<Value>) -> Vec<Value> {
    match value {
        Some(Value::Array(items)) => items,
        _ => Vec::new(),
    }
}

impl Track {
    #[must_use]
    pub(super) fn new(fingers: i32) -> Track {
        let phase = if fingers == FINGERS {
            Phase::PickingAxis
        } else {
            Phase::Rejected
        };
        Track {
            phase,
            ..Track::default()
        }
    }

    #[must_use]
    pub(super) fn is_following(&self) -> bool {
        self.phase == Phase::Following
    }

    fn begin(&mut self, hyprland: &mut dyn Hyprland) -> bool {
        if hyprland.touchpad_off() || hyprland.modifier_held() {
            return false;
        }
        self.options = SwipeOptions::read(hyprland);
        let use_r = py::flag(
            hyprland
                .option("gestures:workspace_swipe_use_r", OptionKind::Bool)
                .as_ref(),
            false,
        );
        let monitors = hyprland
            .query("monitors")
            .map_or_else(Vec::new, |answer| Monitor::all(&answer));
        let workspaces = array(hyprland.query("workspaces"));
        let Some(monitor) = monitors.iter().find(|m| m.focused) else {
            return false;
        };
        let Some(begin) = monitor.active_workspace else {
            return false;
        };
        self.begin_id = begin;
        let Some(neighbours) = self.neighbours(
            &workspaces,
            &monitor.name,
            WorkspaceOrder::from_use_r(use_r),
        ) else {
            return false;
        };
        self.neighbours = neighbours;
        self.neighbours.left != begin || self.options.create_new
    }

    fn neighbours(
        &self,
        workspaces: &[Value],
        monitor_name: &str,
        order: WorkspaceOrder,
    ) -> Option<Neighbours> {
        let begin = self.begin_id;
        let mut ids: Vec<i64> = workspaces
            .iter()
            .filter(|w| w.get("monitor").and_then(Value::as_str) == Some(monitor_name))
            .filter_map(|w| w.get("id").and_then(Value::as_i64))
            .filter(|id| *id > 0)
            .collect();
        ids.sort_unstable();
        let here = ids.iter().position(|id| *id == begin)?;
        if ids.len() < 2 && !self.options.create_new {
            return None;
        }
        let count = ids.len();
        let (left, right) = match order {
            WorkspaceOrder::ById => (begin - 1, begin + 1),
            WorkspaceOrder::OnMonitor => (ids[(here + count - 1) % count], ids[(here + 1) % count]),
        };
        let begin_windows = workspaces
            .iter()
            .find(|w| w.get("id").and_then(Value::as_i64) == Some(begin))
            .and_then(|w| w.get("windows").and_then(Value::as_i64))
            .unwrap_or(0);
        Some(Neighbours {
            left,
            right,
            begin_windows,
        })
    }

    pub(super) fn update(
        &mut self,
        dx: f64,
        dy: f64,
        hyprland: &mut dyn Hyprland,
    ) -> Option<(f64, i64)> {
        match self.phase {
            Phase::Rejected => return None,
            Phase::Following => {}
            Phase::PickingAxis => {
                self.total_x += dx;
                self.total_y += dy;
                if self.total_x.abs() < TRAVEL_BEFORE_PICKING_AXIS
                    && self.total_y.abs() < TRAVEL_BEFORE_PICKING_AXIS
                {
                    return None;
                }
                let horizontal = self.total_x.abs() > self.total_y.abs();
                if !horizontal || !self.begin(hyprland) {
                    self.phase = Phase::Rejected;
                    return None;
                }
                self.phase = Phase::Following;
            }
        }
        Some(self.move_by(dx))
    }

    fn move_by(&mut self, dx: f64) -> (f64, i64) {
        let options = &self.options;
        let moved = self.delta + if options.invert { -dx } else { dx };
        let delta = python_clamp(moved, options.distance);
        self.delta = delta;
        if self.nothing_that_way(delta) {
            self.delta = 0.0;
            return (0.0, self.begin_id);
        }
        if options.direction_lock {
            let sign = if delta < 0.0 { -1 } else { 1 };
            if self.direction != 0 && self.direction != sign {
                self.delta = 0.0;
            } else if self.direction == 0 && delta.abs() > options.direction_lock_threshold {
                self.direction = sign;
            }
        }
        (self.delta.abs() / self.options.distance, self.toward())
    }

    fn nothing_that_way(&self, delta: f64) -> bool {
        let Neighbours {
            left,
            right,
            begin_windows,
        } = self.neighbours;
        let begin = self.begin_id;
        let create_new = self.options.create_new;
        (left == begin && create_new && delta < 0.0)
            || (delta > 0.0 && begin_windows == 0 && right <= begin)
            || (delta < 0.0 && begin <= left)
            || (delta > 0.0 && right < begin && !create_new)
    }

    fn toward(&self) -> i64 {
        if self.delta < 0.0 {
            return self.neighbours.left;
        }
        if self.neighbours.right <= self.begin_id && self.options.create_new {
            self.begin_id + 1
        } else {
            self.neighbours.right
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum WorkspaceOrder {
    ById,
    OnMonitor,
}

impl WorkspaceOrder {
    fn from_use_r(use_r: bool) -> WorkspaceOrder {
        if use_r {
            WorkspaceOrder::ById
        } else {
            WorkspaceOrder::OnMonitor
        }
    }
}

fn python_clamp(value: f64, limit: f64) -> f64 {
    let capped = if limit < value { limit } else { value };
    if capped < -limit { -limit } else { capped }
}

#[cfg(test)]
mod goldens {
    use super::*;
    use serde_json::json;

    const GOLDENS: &str = include_str!("../../../../goldens/swipe.jsonl");

    struct FakeHyprland<'case> {
        case: &'case Value,
        modifier_held: bool,
    }

    impl Hyprland for FakeHyprland<'_> {
        fn option(&mut self, name: &str, _kind: OptionKind) -> Option<Value> {
            let short = name
                .strip_prefix("gestures:workspace_swipe_")
                .unwrap_or(name);
            self.case["options"].get(short).cloned()
        }

        fn query(&mut self, what: &str) -> Option<Value> {
            Some(self.case[what].clone())
        }

        fn modifier_held(&mut self) -> bool {
            self.modifier_held
        }
    }

    fn cases() -> impl Iterator<Item = (&'static str, Value)> {
        GOLDENS
            .lines()
            .map(|line| (line, serde_json::from_str(line).unwrap()))
    }

    fn swipe_with(case: &Value, hyprland: &mut FakeHyprland) -> (Track, Vec<Option<(f64, i64)>>) {
        let fingers = i32::try_from(case["fingers"].as_i64().unwrap()).unwrap();
        let mut track = Track::new(fingers);
        let moves = case["updates"]
            .as_array()
            .unwrap()
            .iter()
            .map(|update| {
                track.update(
                    update[0].as_f64().unwrap(),
                    update[1].as_f64().unwrap(),
                    hyprland,
                )
            })
            .collect();
        (track, moves)
    }

    #[test]
    fn swipes_against_their_python() {
        let mut cases_seen = 0;
        let mut moves_seen = 0;
        for (line, case) in cases() {
            let mut hyprland = FakeHyprland {
                case: &case,
                modifier_held: false,
            };
            let (track, moves) = swipe_with(&case, &mut hyprland);
            moves_seen += moves.iter().filter(|moved| moved.is_some()).count();
            let got: Vec<Value> = moves
                .into_iter()
                .map(|moved| moved.map_or(Value::Null, |(progress, to)| json!([progress, to])))
                .collect();
            assert_eq!(Value::Array(got), case["out"]["moves"], "{line}");
            assert_eq!(
                track.is_following(),
                case["out"]["end"] != "inactive",
                "{line}"
            );
            cases_seen += 1;
        }
        assert_eq!((cases_seen, moves_seen), (48, 713));
    }

    #[test]
    fn a_held_modifier_stops_every_swipe() {
        for (line, case) in cases() {
            let mut hyprland = FakeHyprland {
                case: &case,
                modifier_held: true,
            };
            let (track, moves) = swipe_with(&case, &mut hyprland);
            assert!(moves.iter().all(Option::is_none), "{line}");
            assert!(!track.is_following(), "{line}");
        }
    }
}
