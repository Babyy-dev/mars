use serde_json::Value;

const FINGERS: i32 = 3;
const TRAVEL_BEFORE_PICKING_AXIS: f64 = 5.0;
const SHORTEST_SWIPE_THAT_MOVES: f64 = 2.0;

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
    cancel_ratio: f64,
    min_speed_to_force: f64,
}

impl SwipeOptions {
    fn read(hyprland: &mut dyn Hyprland) -> SwipeOptions {
        let mut option = |name: &str, kind: OptionKind| {
            hyprland.option(&format!("gestures:workspace_swipe_{name}"), kind)
        };
        SwipeOptions {
            distance: number(option("distance", OptionKind::Int), 300.0).max(1.0),
            invert: flag(option("invert", OptionKind::Bool), true),
            create_new: flag(option("create_new", OptionKind::Bool), true),
            direction_lock: flag(option("direction_lock", OptionKind::Bool), true),
            direction_lock_threshold: number(
                option("direction_lock_threshold", OptionKind::Int),
                10.0,
            ),
            cancel_ratio: number(option("cancel_ratio", OptionKind::Float), 0.5),
            min_speed_to_force: number(option("min_speed_to_force", OptionKind::Int), 30.0),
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
    speed: f64,
    points: f64,
    options: SwipeOptions,
    pub begin_id: i64,
    neighbours: Neighbours,
}

fn number(value: Option<Value>, default: f64) -> f64 {
    match value {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(default),
        Some(Value::Bool(b)) => f64::from(u8::from(b)),
        _ => default,
    }
}

fn flag(value: Option<Value>, default: bool) -> bool {
    match value {
        Some(Value::Bool(b)) => b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        _ => default,
    }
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
        if hyprland.touchpad_off() {
            return false;
        }
        self.options = SwipeOptions::read(hyprland);
        let use_r = flag(
            hyprland.option("gestures:workspace_swipe_use_r", OptionKind::Bool),
            false,
        );
        let monitors = array(hyprland.query("monitors"));
        let workspaces = array(hyprland.query("workspaces"));
        let Some(monitor) = monitors
            .iter()
            .find(|m| crate::modules::vpn::model::truthy(m.get("focused")))
        else {
            return false;
        };
        let Some(begin) = monitor
            .get("activeWorkspace")
            .and_then(|a| a.get("id"))
            .and_then(Value::as_i64)
        else {
            return false;
        };
        self.begin_id = begin;
        let Some(neighbours) = self.neighbours(
            &workspaces,
            monitor.get("name"),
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
        monitor_name: Option<&Value>,
        order: WorkspaceOrder,
    ) -> Option<Neighbours> {
        let begin = self.begin_id;
        let mut ids: Vec<i64> = workspaces
            .iter()
            .filter(|w| w.get("monitor") == monitor_name)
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
        self.speed = (self.speed * self.points + (self.delta - moved).abs()) / (self.points + 1.0);
        self.points += 1.0;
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

    #[must_use]
    pub(super) fn end(&self) -> Option<i64> {
        let travel = self.delta.abs();
        let options = &self.options;
        let too_short = travel < options.distance * options.cancel_ratio;
        let too_slow = options.min_speed_to_force == 0.0 || self.speed < options.min_speed_to_force;
        if (too_short && too_slow) || travel < SHORTEST_SWIPE_THAT_MOVES {
            return None;
        }
        Some(self.toward())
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

    struct FakeHyprland<'case>(&'case Value);

    impl Hyprland for FakeHyprland<'_> {
        fn option(&mut self, name: &str, _kind: OptionKind) -> Option<Value> {
            let short = name
                .strip_prefix("gestures:workspace_swipe_")
                .unwrap_or(name);
            self.0["options"].get(short).cloned()
        }

        fn query(&mut self, what: &str) -> Option<Value> {
            Some(self.0[what].clone())
        }
    }

    #[test]
    fn swipes_against_their_python() {
        let mut cases = 0;
        let mut moves = 0;
        for line in GOLDENS.lines() {
            let case: Value = serde_json::from_str(line).unwrap();
            let mut hyprland = FakeHyprland(&case);
            let fingers = i32::try_from(case["fingers"].as_i64().unwrap()).unwrap();
            let mut track = Track::new(fingers);
            let got: Vec<Value> = case["updates"]
                .as_array()
                .unwrap()
                .iter()
                .map(|update| {
                    let dx = update[0].as_f64().unwrap();
                    let dy = update[1].as_f64().unwrap();
                    let moved = track.update(dx, dy, &mut hyprland);
                    moves += usize::from(moved.is_some());
                    moved.map_or(Value::Null, |(progress, to)| json!([progress, to]))
                })
                .collect();
            assert_eq!(Value::Array(got), case["out"]["moves"], "{line}");
            let end = if track.is_following() {
                json!(track.end())
            } else {
                json!("inactive")
            };
            assert_eq!(end, case["out"]["end"], "{line}");
            cases += 1;
        }
        assert_eq!((cases, moves), (1008, 10024));
    }
}
