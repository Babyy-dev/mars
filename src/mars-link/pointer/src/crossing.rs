use std::collections::HashMap;
use std::time::Duration;
use std::time::Instant;

use crate::display::Display;
use crate::edges::Edge;
use crate::edges::Rect;
use crate::edges::Side;
use crate::keys;
use crate::keys::HeldKeys;
use crate::report::KeyboardReport;
use crate::report::LARGEST_MOVE;
use crate::report::MouseReport;
use crate::report::Report;

pub const PX_PER_HID_UNIT: f64 = 2.04;
pub const LEAVE_PUSH_LAYOUT_PX: f64 = 40.0;
pub const LANDING_INSIDE_LAYOUT_PX: f64 = 24.0;
pub const SETTLE_AFTER_HOMING: Duration = Duration::from_millis(300);
pub const QUIET_HAND_BACK: Duration = Duration::from_secs(30);
pub const READER_SILENCE: Duration = Duration::from_secs(1);
pub const ESCAPE_HOLD: Duration = Duration::from_secs(3);
pub const REPEAT_GAP: Duration = Duration::from_millis(60);
pub const REPEAT_AFTER_HELD: Duration = Duration::from_millis(150);
pub const SCROLL_PX_PER_STEP: f64 = 15.0;
pub const DISCRETE_PER_STEP: f64 = 120.0;
const FIRST_BUTTON: u32 = 0x110;
const BUTTONS: u32 = 5;

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Display {
        device: String,
        display: Display,
    },
    Placed {
        device: String,
        place: Option<Rect>,
    },
    Listening {
        device: String,
        listening: bool,
    },
    LinkLost {
        device: String,
    },
    Entered {
        device: String,
        edge: Edge,
        cursor: (f64, f64),
    },
    Deactivated,
    Motion {
        dx: f64,
        dy: f64,
    },
    Button {
        code: u32,
        pressed: bool,
    },
    Scroll {
        dx: f64,
        dy: f64,
    },
    ScrollSteps {
        dx: i32,
        dy: i32,
    },
    Key {
        code: u32,
        pressed: bool,
    },
    ReaderAlive,
    Tick,
    SendFailed,
    FellBehind,
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    PushedBack,
    EscapeHeld,
    Quiet,
    ReaderSilent,
    StoppedListening,
    LinkLost,
    Unplaced,
    SendFailed,
    Compositor,
    Limit,
    FellBehind,
    Stopped,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Send { device: String, report: Report },
    Release { cursor: Option<(f64, f64)> },
    Arrived { device: String },
    Left { device: String, why: Why },
}

#[derive(Debug, Default, Clone)]
struct Target {
    display: Option<Display>,
    place: Option<Rect>,
    listening: bool,
}

impl Target {
    fn ready(&self) -> Option<(Display, Rect)> {
        self.listening.then_some(())?;
        Some((self.display?, self.place?))
    }
}

#[derive(Debug, Clone)]
struct Visit {
    device: String,
    edge: Edge,
    display: Display,
    position: (f64, f64),
    remainder: (f64, f64),
    pushed_back: f64,
    homed_at: Instant,
    entered_at: Instant,
    last_input: Instant,
    reader_heard: Instant,
    buttons: u8,
    keys: HeldKeys,
    pressed_at: HashMap<u32, Instant>,
    escape_down: Option<Instant>,
    lifted: Option<(u32, Instant)>,
    scrolled: (f64, f64),
}

#[derive(Debug, Default)]
pub struct Crossing {
    targets: HashMap<String, Target>,
    visit: Option<Visit>,
    visit_limit: Option<Duration>,
}

struct Step {
    units: i16,
    position: f64,
    beyond: f64,
    remainder: f64,
}

fn step(position: f64, extent: f64, delta_px: f64, remainder: f64) -> Step {
    let wanted = delta_px / PX_PER_HID_UNIT + remainder;
    let units = wanted
        .trunc()
        .clamp(-f64::from(LARGEST_MOVE), f64::from(LARGEST_MOVE));
    let raw = position + units * PX_PER_HID_UNIT;
    let clamped = raw.clamp(0.0, extent - 1.0);
    Step {
        units: units_of(units),
        position: clamped,
        beyond: raw - clamped,
        remainder: wanted - units,
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "callers clamp the value into i16's range first"
)]
fn units_of(value: f64) -> i16 {
    value as i16
}

fn homed(target: f64, extent: f64) -> (i16, f64) {
    let units = (target / PX_PER_HID_UNIT)
        .round()
        .clamp(0.0, f64::from(LARGEST_MOVE));
    let position = (units * PX_PER_HID_UNIT).clamp(0.0, extent - 1.0);
    (units_of(units), position)
}

fn extents(display: &Display) -> (f64, f64) {
    (display.width_px(), display.height_px())
}

fn px_per_layout(display: &Display, place: Option<Rect>) -> (f64, f64) {
    match place {
        Some(place) if place.width > 0 && place.height > 0 => (
            display.width_px() / f64::from(place.width),
            display.height_px() / f64::from(place.height),
        ),
        _ => (display.px_per_logical(), display.px_per_logical()),
    }
}

impl Crossing {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_visit_limit(&mut self, limit: Option<Duration>) {
        self.visit_limit = limit;
    }

    #[must_use]
    pub fn visiting(&self) -> Option<&str> {
        self.visit.as_ref().map(|visit| visit.device.as_str())
    }

    pub fn ready(&self) -> impl Iterator<Item = (&str, Rect)> {
        self.targets.iter().filter_map(|(device, target)| {
            target.ready().map(|(_, place)| (device.as_str(), place))
        })
    }

    pub fn handle(&mut self, now: Instant, event: Event) -> Vec<Act> {
        let mut acts = self.settle_lifted(now, &event);
        acts.extend(self.handle_event(now, event));
        acts
    }

    fn settle_lifted(&mut self, now: Instant, event: &Event) -> Vec<Act> {
        let Some(visit) = self.visit.as_mut() else {
            return Vec::new();
        };
        let Some((code, at)) = visit.lifted else {
            return Vec::new();
        };
        let in_time = now.duration_since(at) < REPEAT_GAP;
        let repeat = matches!(*event, Event::Key { code: again, pressed: true } if again == code);
        let input = matches!(
            event,
            Event::Motion { .. }
                | Event::Button { .. }
                | Event::Scroll { .. }
                | Event::ScrollSteps { .. }
                | Event::Key { .. }
        );
        if in_time && (repeat || !input) {
            return Vec::new();
        }
        visit.lifted = None;
        self.key_up(code)
    }

    fn handle_event(&mut self, now: Instant, event: Event) -> Vec<Act> {
        match event {
            Event::Display { device, display } => self.display_changed(now, &device, display),
            Event::Placed { device, place } => {
                self.targets.entry(device.clone()).or_default().place = place;
                self.leave_if_visiting(&device, place.is_none(), Why::Unplaced)
            }
            Event::Listening { device, listening } => {
                self.targets.entry(device.clone()).or_default().listening = listening;
                self.leave_if_visiting(&device, !listening, Why::StoppedListening)
            }
            Event::LinkLost { device } => self.leave_if_visiting(&device, true, Why::LinkLost),
            Event::Entered {
                device,
                edge,
                cursor,
            } => self.enter(now, &device, edge, cursor),
            Event::Deactivated => self.leave(Why::Compositor),
            Event::SendFailed => self.leave(Why::SendFailed),
            Event::FellBehind => self.leave(Why::FellBehind),
            Event::Stop => self.leave(Why::Stopped),
            Event::ReaderAlive => {
                if let Some(visit) = &mut self.visit {
                    visit.reader_heard = now;
                }
                Vec::new()
            }
            Event::Tick => self.tick(now),
            input => self.input(now, &input),
        }
    }

    fn display_changed(&mut self, now: Instant, device: &str, display: Display) -> Vec<Act> {
        self.targets.entry(device.to_owned()).or_default().display = Some(display);
        let Some(visit) = self.visit.as_mut().filter(|visit| visit.device == device) else {
            return Vec::new();
        };
        if visit.display == display {
            return Vec::new();
        }
        let (old_width, old_height) = extents(&visit.display);
        let (width, height) = extents(&display);
        let target = (
            visit.position.0 / old_width * width,
            visit.position.1 / old_height * height,
        );
        visit.display = display;
        let reports = Self::home(visit, now, target);
        reports
            .into_iter()
            .map(|report| Act::Send {
                device: device.to_owned(),
                report,
            })
            .collect()
    }

    fn home(visit: &mut Visit, now: Instant, target: (f64, f64)) -> [Report; 2] {
        let (width, height) = extents(&visit.display);
        let (units_x, x) = homed(target.0, width);
        let (units_y, y) = homed(target.1, height);
        visit.position = (x, y);
        visit.remainder = (0.0, 0.0);
        visit.pushed_back = 0.0;
        visit.homed_at = now;
        let corner = MouseReport {
            buttons: visit.buttons,
            dx: -LARGEST_MOVE,
            dy: -LARGEST_MOVE,
            ..MouseReport::default()
        };
        let onto = MouseReport {
            buttons: visit.buttons,
            dx: units_x,
            dy: units_y,
            ..MouseReport::default()
        };
        [Report::Mouse(corner), Report::Mouse(onto)]
    }

    fn enter(&mut self, now: Instant, device: &str, edge: Edge, cursor: (f64, f64)) -> Vec<Act> {
        let mut acts = self.leave_quietly();
        let Some((display, place)) = self.targets.get(device).and_then(Target::ready) else {
            acts.push(Act::Release {
                cursor: Some(Self::laptop_point(&edge, cursor)),
            });
            return acts;
        };
        let (width, height) = extents(&display);
        let (scale_x, scale_y) = px_per_layout(&display, Some(place));
        let target = match edge.side {
            Side::Right => (0.0, (cursor.1 - f64::from(place.y)) * scale_y),
            Side::Left => (width - 1.0, (cursor.1 - f64::from(place.y)) * scale_y),
            Side::Below => ((cursor.0 - f64::from(place.x)) * scale_x, 0.0),
            Side::Above => ((cursor.0 - f64::from(place.x)) * scale_x, height - 1.0),
        };
        let mut visit = Visit {
            device: device.to_owned(),
            edge,
            display,
            position: (0.0, 0.0),
            remainder: (0.0, 0.0),
            pushed_back: 0.0,
            homed_at: now,
            entered_at: now,
            last_input: now,
            reader_heard: now,
            buttons: 0,
            keys: HeldKeys::default(),
            pressed_at: HashMap::new(),
            escape_down: None,
            lifted: None,
            scrolled: (0.0, 0.0),
        };
        let reports = Self::home(&mut visit, now, target);
        self.visit = Some(visit);
        acts.push(Act::Arrived {
            device: device.to_owned(),
        });
        acts.extend(reports.into_iter().map(|report| Act::Send {
            device: device.to_owned(),
            report,
        }));
        acts
    }

    fn laptop_point(edge: &Edge, along_cursor: (f64, f64)) -> (f64, f64) {
        let inward = match edge.side {
            Side::Left | Side::Above => LANDING_INSIDE_LAYOUT_PX,
            Side::Right | Side::Below => -LANDING_INSIDE_LAYOUT_PX,
        };
        let across = f64::from(edge.laptop_side()) + inward;
        let clamp = |along: f64| along.clamp(f64::from(edge.from), f64::from(edge.to));
        if edge.side.is_horizontal() {
            (across, clamp(along_cursor.1))
        } else {
            (clamp(along_cursor.0), across)
        }
    }

    fn input(&mut self, now: Instant, input: &Event) -> Vec<Act> {
        let Some(visit) = self.visit.as_mut() else {
            return Vec::new();
        };
        visit.last_input = now;
        let report = match *input {
            Event::Motion { dx, dy } => return self.motion(now, dx, dy),
            Event::Button { code, pressed } => Self::button(visit, code, pressed),
            Event::Scroll { dx, dy } => {
                Self::scroll(visit, dx / SCROLL_PX_PER_STEP, dy / SCROLL_PX_PER_STEP)
            }
            Event::ScrollSteps { dx, dy } => Self::scroll(
                visit,
                f64::from(dx) / DISCRETE_PER_STEP,
                f64::from(dy) / DISCRETE_PER_STEP,
            ),
            Event::Key { code, pressed } => return self.key(now, code, pressed),
            _ => None,
        };
        self.sent(report.into_iter().collect())
    }

    fn sent(&self, reports: Vec<Report>) -> Vec<Act> {
        let Some(visit) = &self.visit else {
            return Vec::new();
        };
        reports
            .into_iter()
            .map(|report| Act::Send {
                device: visit.device.clone(),
                report,
            })
            .collect()
    }

    fn button(visit: &mut Visit, code: u32, pressed: bool) -> Option<Report> {
        let index = code
            .checked_sub(FIRST_BUTTON)
            .filter(|&index| index < BUTTONS)?;
        let bit = 1u8 << index;
        let buttons = if pressed {
            visit.buttons | bit
        } else {
            visit.buttons & !bit
        };
        if buttons == visit.buttons {
            return None;
        }
        visit.buttons = buttons;
        Some(Report::Mouse(MouseReport {
            buttons,
            ..MouseReport::default()
        }))
    }

    fn scroll(visit: &mut Visit, right_steps: f64, down_steps: f64) -> Option<Report> {
        visit.scrolled.0 += right_steps;
        visit.scrolled.1 += down_steps;
        let whole = |steps: f64| steps.trunc().clamp(-127.0, 127.0);
        let (pan, down) = (whole(visit.scrolled.0), whole(visit.scrolled.1));
        if pan == 0.0 && down == 0.0 {
            return None;
        }
        visit.scrolled.0 -= pan;
        visit.scrolled.1 -= down;
        Some(Report::Mouse(MouseReport {
            buttons: visit.buttons,
            wheel: steps_of(-down),
            pan: steps_of(pan),
            ..MouseReport::default()
        }))
    }

    fn place_of(&self, device: &str) -> Option<Rect> {
        self.targets.get(device).and_then(|target| target.place)
    }

    fn motion(&mut self, now: Instant, dx: f64, dy: f64) -> Vec<Act> {
        let place = self
            .visit
            .as_ref()
            .and_then(|visit| self.place_of(&visit.device));
        let Some(visit) = self.visit.as_mut() else {
            return Vec::new();
        };
        let (scale_x, scale_y) = px_per_layout(&visit.display, place);
        let (width, height) = extents(&visit.display);
        let along_x = step(visit.position.0, width, dx * scale_x, visit.remainder.0);
        let along_y = step(visit.position.1, height, dy * scale_y, visit.remainder.1);
        let (facing_delta, facing_beyond, toward_laptop, scale) = match visit.edge.side {
            Side::Right => (dx, along_x.beyond, -1.0, scale_x),
            Side::Left => (dx, along_x.beyond, 1.0, scale_x),
            Side::Below => (dy, along_y.beyond, -1.0, scale_y),
            Side::Above => (dy, along_y.beyond, 1.0, scale_y),
        };
        visit.position = (along_x.position, along_y.position);
        visit.remainder = (along_x.remainder, along_y.remainder);
        if facing_delta * toward_laptop > 0.0 && facing_beyond * toward_laptop > 0.0 {
            visit.pushed_back += facing_beyond.abs() / scale;
        } else if facing_delta * toward_laptop < 0.0 {
            visit.pushed_back = 0.0;
        }
        let settled = now.duration_since(visit.homed_at) >= SETTLE_AFTER_HOMING;
        if settled && visit.pushed_back >= LEAVE_PUSH_LAYOUT_PX {
            return self.leave(Why::PushedBack);
        }
        if along_x.units == 0 && along_y.units == 0 {
            return Vec::new();
        }
        let report = Report::Mouse(MouseReport {
            buttons: visit.buttons,
            dx: along_x.units,
            dy: along_y.units,
            ..MouseReport::default()
        });
        self.sent(vec![report])
    }

    fn key(&mut self, now: Instant, code: u32, pressed: bool) -> Vec<Act> {
        let Some(visit) = self.visit.as_mut() else {
            return Vec::new();
        };
        if pressed {
            if visit.lifted.is_some_and(|(lifted, _)| lifted == code) {
                visit.lifted = None;
                return Vec::new();
            }
            if code == keys::ESCAPE {
                visit.escape_down.get_or_insert(now);
                return Vec::new();
            }
            let Some(usage) = keys::usage(code) else {
                return Vec::new();
            };
            visit.pressed_at.entry(code).or_insert(now);
            let report = visit.keys.press(usage);
            return self.sent(report.map(Report::Keyboard).into_iter().collect());
        }
        let down = if code == keys::ESCAPE {
            visit.escape_down
        } else {
            visit.pressed_at.get(&code).copied()
        };
        if down.is_some_and(|down| now.duration_since(down) >= REPEAT_AFTER_HELD) {
            visit.lifted = Some((code, now));
            return Vec::new();
        }
        self.key_up(code)
    }

    fn key_up(&mut self, code: u32) -> Vec<Act> {
        let Some(visit) = self.visit.as_mut() else {
            return Vec::new();
        };
        if code == keys::ESCAPE {
            if visit.escape_down.take().is_none() {
                return Vec::new();
            }
            let Some(escape) = keys::usage(keys::ESCAPE) else {
                return Vec::new();
            };
            let tapped = [visit.keys.press(escape), visit.keys.release(escape)];
            let reports = tapped.into_iter().flatten().map(Report::Keyboard).collect();
            return self.sent(reports);
        }
        visit.pressed_at.remove(&code);
        let Some(usage) = keys::usage(code) else {
            return Vec::new();
        };
        let report = visit.keys.release(usage);
        self.sent(report.map(Report::Keyboard).into_iter().collect())
    }

    fn tick(&mut self, now: Instant) -> Vec<Act> {
        let Some(visit) = &self.visit else {
            return Vec::new();
        };
        let why = if visit
            .escape_down
            .is_some_and(|down| now.duration_since(down) >= ESCAPE_HOLD)
        {
            Why::EscapeHeld
        } else if self
            .visit_limit
            .is_some_and(|limit| now.duration_since(visit.entered_at) >= limit)
        {
            Why::Limit
        } else if now.duration_since(visit.reader_heard) >= READER_SILENCE {
            Why::ReaderSilent
        } else if now.duration_since(visit.last_input) >= QUIET_HAND_BACK {
            Why::Quiet
        } else {
            return Vec::new();
        };
        self.leave(why)
    }

    fn leave_if_visiting(&mut self, device: &str, gone: bool, why: Why) -> Vec<Act> {
        if gone && self.visiting() == Some(device) {
            self.leave(why)
        } else {
            Vec::new()
        }
    }

    fn leave_quietly(&mut self) -> Vec<Act> {
        let Some(visit) = self.visit.take() else {
            return Vec::new();
        };
        let mut acts = Self::let_go(&visit);
        acts.push(Act::Left {
            device: visit.device,
            why: Why::Compositor,
        });
        acts
    }

    fn let_go(visit: &Visit) -> Vec<Act> {
        let mut acts = Vec::new();
        if visit.buttons != 0 {
            acts.push(Act::Send {
                device: visit.device.clone(),
                report: Report::Mouse(MouseReport::default()),
            });
        }
        if visit.keys.any() {
            acts.push(Act::Send {
                device: visit.device.clone(),
                report: Report::Keyboard(KeyboardReport::default()),
            });
        }
        acts
    }

    fn leave(&mut self, why: Why) -> Vec<Act> {
        let Some(visit) = self.visit.take() else {
            return Vec::new();
        };
        let device_hears = matches!(
            why,
            Why::PushedBack
                | Why::EscapeHeld
                | Why::Quiet
                | Why::ReaderSilent
                | Why::Unplaced
                | Why::Compositor
                | Why::Limit
                | Why::FellBehind
                | Why::Stopped
        );
        let mut acts = if device_hears {
            Self::let_go(&visit)
        } else {
            Vec::new()
        };
        if why != Why::Compositor {
            acts.push(Act::Release {
                cursor: Some(self.leaving_point(&visit)),
            });
        }
        acts.push(Act::Left {
            device: visit.device,
            why,
        });
        acts
    }

    fn leaving_point(&self, visit: &Visit) -> (f64, f64) {
        let place = self.place_of(&visit.device);
        let (scale_x, scale_y) = px_per_layout(&visit.display, place);
        let along = match place {
            Some(place) => (
                f64::from(place.x) + visit.position.0 / scale_x,
                f64::from(place.y) + visit.position.1 / scale_y,
            ),
            None => (f64::from(visit.edge.from), f64::from(visit.edge.from)),
        };
        Self::laptop_point(&visit.edge, along)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "callers clamp the value into i8's range first"
)]
fn steps_of(value: f64) -> i8 {
    value as i8
}
