use std::time::Duration;
use std::time::Instant;

use mars_link_pointer::Display;
use mars_link_pointer::Edge;
use mars_link_pointer::Event;
use mars_link_pointer::Pilot;
use mars_link_pointer::Rect;
use mars_link_pointer::Side;
use mars_link_pointer::Visited;
use mars_link_pointer::Why;
use mars_link_pointer::crossing::ESCAPE_HOLD;
use mars_link_pointer::crossing::LANDING_INSIDE_LAYOUT_PX;
use mars_link_pointer::crossing::PX_PER_HID_UNIT;
use mars_link_pointer::crossing::QUIET_HAND_BACK;
use mars_link_pointer::crossing::READER_SILENCE;
use mars_link_pointer::crossing::REPEAT_GAP;
use mars_link_pointer::crossing::SETTLE_AFTER_HOMING;
use mars_link_pointer::keys::ESCAPE;
use mars_link_pointer::pilot::CaptureControl;
use mars_link_pointer::pilot::HidSink;
use mars_link_pointer::report::KeyboardReport;
use mars_link_pointer::report::LARGEST_MOVE;
use mars_link_pointer::report::MouseReport;
use mars_link_pointer::report::Report;

const TABLET: &str = "tablet";
const TICK: Duration = Duration::from_millis(100);
const BTN_LEFT: u32 = 0x110;
const KEY_A: u32 = 30;
const HYPRLAND_REPEAT_DELAY: Duration = Duration::from_millis(600);
const HYPRLAND_REPEAT_EVERY: Duration = Duration::from_millis(25);
const QUICK_TAP: Duration = Duration::from_millis(80);
const BETWEEN_TAPS: Duration = Duration::from_millis(30);

#[derive(Default)]
struct FakeSink {
    sent: Vec<(String, Report)>,
    broken: bool,
}

impl HidSink for FakeSink {
    fn send(&mut self, device: &str, report: Report) -> bool {
        if self.broken {
            return false;
        }
        self.sent.push((device.to_owned(), report));
        true
    }
}

#[derive(Default)]
struct FakeCapture {
    released: Vec<Option<(f64, f64)>>,
}

impl CaptureControl for FakeCapture {
    fn release(&mut self, cursor: Option<(f64, f64)>) {
        self.released.push(cursor);
    }
}

struct Run {
    pilot: Pilot<FakeSink, FakeCapture>,
    now: Instant,
    visited: Vec<Visited>,
}

const LAPTOP: Rect = Rect {
    x: 0,
    y: 0,
    width: 1800,
    height: 1125,
};

const BESIDE_LAPTOP: Rect = Rect {
    x: 1800,
    y: 249,
    width: 1400,
    height: 876,
};

const RIGHT_EDGE: Edge = Edge {
    side: Side::Right,
    across: 1800,
    from: 249,
    to: 1124,
};

fn landscape() -> Display {
    Display::new(2800, 1752, 0, 320).expect("valid")
}

fn portrait() -> Display {
    Display::new(1752, 2800, 90, 320).expect("valid")
}

impl Run {
    fn new() -> Run {
        Run {
            pilot: Pilot::new(FakeSink::default(), FakeCapture::default(), None),
            now: Instant::now(),
            visited: Vec::new(),
        }
    }

    fn ready() -> Run {
        let mut run = Run::new();
        run.feed(Event::Screens {
            screens: vec![LAPTOP],
        });
        run.feed(Event::Display {
            device: TABLET.into(),
            display: landscape(),
        });
        run.feed(Event::Placed {
            device: TABLET.into(),
            place: Some(BESIDE_LAPTOP),
        });
        run.feed(Event::Listening {
            device: TABLET.into(),
            listening: true,
        });
        run
    }

    fn feed(&mut self, event: Event) {
        let visited = self.pilot.handle(self.now, event);
        self.visited.extend(visited);
    }

    fn enter_at(&mut self, y: f64) {
        self.feed(Event::Entered {
            device: TABLET.into(),
            edge: RIGHT_EDGE,
            cursor: (1799.0, y),
        });
    }

    fn wait(&mut self, how_long: Duration) {
        let until = self.now + how_long;
        while self.now < until {
            self.now += TICK;
            self.feed(Event::ReaderAlive);
            self.feed(Event::Tick);
        }
    }

    fn key(&mut self, code: u32, pressed: bool) {
        self.feed(Event::Key { code, pressed });
    }

    fn hold_as_hyprland_repeats(&mut self, code: u32, how_long: Duration) {
        let pressed = self.now;
        self.key(code, true);
        let mut repeat = pressed + HYPRLAND_REPEAT_DELAY;
        while repeat < pressed + how_long && self.pilot.crossing().visiting().is_some() {
            while self.now + TICK <= repeat {
                self.now += TICK;
                self.feed(Event::ReaderAlive);
                self.feed(Event::Tick);
            }
            self.now = repeat;
            self.key(code, false);
            self.feed(Event::Tick);
            self.key(code, true);
            self.feed(Event::ReaderAlive);
            repeat += HYPRLAND_REPEAT_EVERY;
        }
    }

    fn keyboard_sent(&mut self) -> Vec<KeyboardReport> {
        self.sent()
            .into_iter()
            .filter_map(|report| match report {
                Report::Keyboard(keys) => Some(keys),
                Report::Mouse(_) => None,
            })
            .collect()
    }

    fn sent(&mut self) -> Vec<Report> {
        self.pilot
            .sink()
            .sent
            .drain(..)
            .map(|(_, report)| report)
            .collect()
    }

    fn released(&mut self) -> Vec<Option<(f64, f64)>> {
        self.pilot.capture().released.drain(..).collect()
    }

    fn left(&self) -> Option<Why> {
        self.visited.iter().rev().find_map(|visited| match visited {
            Visited::Left(_, why) => Some(*why),
            Visited::Arrived(_) => None,
        })
    }
}

fn mouse(dx: i16, dy: i16) -> Report {
    Report::Mouse(MouseReport {
        dx,
        dy,
        ..MouseReport::default()
    })
}

#[test]
fn a_device_that_is_not_listening_is_never_captured() {
    let mut run = Run::new();
    run.feed(Event::Display {
        device: TABLET.into(),
        display: landscape(),
    });
    run.feed(Event::Placed {
        device: TABLET.into(),
        place: Some(BESIDE_LAPTOP),
    });
    assert_eq!(run.pilot.crossing().ready().count(), 0);
    run.enter_at(500.0);
    assert_eq!(
        run.released(),
        vec![Some((1799.0 - LANDING_INSIDE_LAYOUT_PX, 500.0))]
    );
    assert!(run.sent().is_empty());
    assert!(run.visited.is_empty());
    assert_eq!(run.pilot.crossing().visiting(), None);
}

#[test]
fn entering_homes_the_device_pointer_beside_the_laptop_pointer() {
    let mut run = Run::ready();
    run.enter_at(500.0);
    assert_eq!(run.visited, vec![Visited::Arrived(TABLET.into())]);
    assert_eq!(
        run.sent(),
        vec![mouse(-LARGEST_MOVE, -LARGEST_MOVE), mouse(0, 246)]
    );
    run.feed(Event::Motion { dx: 100.0, dy: 0.0 });
    assert_eq!(run.sent(), vec![mouse(98, 0)]);
}

#[test]
fn a_wobble_right_after_entering_does_not_leave() {
    let mut run = Run::ready();
    run.enter_at(500.0);
    run.feed(Event::Motion { dx: -60.0, dy: 0.0 });
    assert_eq!(run.pilot.crossing().visiting(), Some(TABLET));
    assert!(run.released().is_empty());
}

#[test]
fn pushing_back_past_the_edge_returns_the_pointer_where_it_left() {
    let mut run = Run::ready();
    run.enter_at(500.0);
    run.wait(SETTLE_AFTER_HOMING);
    run.feed(Event::Motion { dx: 0.0, dy: 100.0 });
    run.feed(Event::Motion { dx: -20.0, dy: 0.0 });
    assert!(run.released().is_empty());
    run.feed(Event::Motion { dx: 30.0, dy: 0.0 });
    run.feed(Event::Motion { dx: -30.0, dy: 0.0 });
    run.feed(Event::Motion { dx: -30.0, dy: 0.0 });
    assert!(run.released().is_empty());
    run.feed(Event::Motion { dx: -30.0, dy: 0.0 });
    let released = run.released();
    assert_eq!(released.len(), 1);
    let (x, y) = released[0].expect("a place");
    assert!((x - (1799.0 - LANDING_INSIDE_LAYOUT_PX)).abs() < f64::EPSILON);
    assert!((y - 600.0).abs() < 1.5, "left at {y}");
    assert_eq!(run.left(), Some(Why::PushedBack));
}

#[test]
fn held_keys_and_buttons_are_let_go_on_the_device_before_the_hand_back() {
    let mut run = Run::ready();
    run.enter_at(500.0);
    run.sent();
    run.feed(Event::Button {
        code: BTN_LEFT,
        pressed: true,
    });
    run.feed(Event::Key {
        code: KEY_A,
        pressed: true,
    });
    assert_eq!(run.sent().len(), 2);
    run.wait(SETTLE_AFTER_HOMING);
    run.feed(Event::Motion { dx: -30.0, dy: 0.0 });
    run.sent();
    run.feed(Event::Motion { dx: -30.0, dy: 0.0 });
    assert_eq!(
        run.sent(),
        vec![mouse(0, 0), Report::Keyboard(KeyboardReport::default())]
    );
    assert_eq!(run.released().len(), 1);
}

#[test]
fn a_tapped_escape_reaches_the_device_and_a_held_one_comes_home() {
    let mut run = Run::ready();
    run.enter_at(500.0);
    run.sent();
    run.feed(Event::Key {
        code: ESCAPE,
        pressed: true,
    });
    assert!(run.sent().is_empty());
    run.feed(Event::Key {
        code: ESCAPE,
        pressed: false,
    });
    assert_eq!(run.sent().len(), 2);
    run.feed(Event::Key {
        code: ESCAPE,
        pressed: true,
    });
    run.wait(ESCAPE_HOLD);
    assert_eq!(run.left(), Some(Why::EscapeHeld));
    assert_eq!(run.released().len(), 1);
    run.feed(Event::Key {
        code: ESCAPE,
        pressed: false,
    });
    assert!(run.sent().is_empty());
}

#[test]
fn a_silent_reader_hands_back_without_any_input() {
    let mut run = Run::ready();
    run.enter_at(500.0);
    for _ in 0..10 {
        run.now += TICK;
        run.feed(Event::Tick);
    }
    assert_eq!(run.left(), Some(Why::ReaderSilent));
    assert_eq!(run.released().len(), 1);
    assert!(READER_SILENCE <= TICK * 10);
}

#[test]
fn no_input_for_long_enough_hands_back() {
    let mut run = Run::ready();
    run.enter_at(500.0);
    run.wait(QUIET_HAND_BACK.saturating_sub(TICK));
    assert_eq!(run.pilot.crossing().visiting(), Some(TABLET));
    run.wait(TICK * 2);
    assert_eq!(run.left(), Some(Why::Quiet));
}

#[test]
fn losing_the_device_releases_at_once_without_sending() {
    for lost in [
        Event::LinkLost {
            device: TABLET.into(),
        },
        Event::Listening {
            device: TABLET.into(),
            listening: false,
        },
        Event::Placed {
            device: TABLET.into(),
            place: None,
        },
    ] {
        let mut run = Run::ready();
        run.enter_at(500.0);
        run.sent();
        run.feed(lost);
        assert_eq!(run.released().len(), 1);
        assert_eq!(run.pilot.crossing().visiting(), None);
    }
}

#[test]
fn a_failed_send_releases() {
    let mut run = Run::ready();
    run.enter_at(500.0);
    run.pilot.sink().broken = true;
    run.feed(Event::Motion { dx: 10.0, dy: 0.0 });
    assert_eq!(run.left(), Some(Why::SendFailed));
    assert_eq!(run.released().len(), 1);
}

#[test]
fn turning_the_device_rehomes_it_at_the_same_spot_and_it_can_still_leave() {
    let mut run = Run::ready();
    run.enter_at(500.0);
    run.feed(Event::Motion { dx: 700.0, dy: 0.0 });
    run.sent();
    run.feed(Event::Display {
        device: TABLET.into(),
        display: portrait(),
    });
    let rehomed = run.sent();
    assert_eq!(rehomed[0], mouse(-LARGEST_MOVE, -LARGEST_MOVE));
    let Report::Mouse(onto) = rehomed[1] else {
        panic!("a mouse report");
    };
    let x = f64::from(onto.dx) * PX_PER_HID_UNIT;
    let y = f64::from(onto.dy) * PX_PER_HID_UNIT;
    assert!((x - 1400.0 / 2800.0 * 1752.0).abs() < 3.0, "x {x}");
    assert!((y - 502.0 / 1752.0 * 2800.0).abs() < 3.0, "y {y}");
    run.feed(Event::Placed {
        device: TABLET.into(),
        place: Some(Rect {
            x: 1800,
            y: 0,
            width: 876,
            height: 1400,
        }),
    });
    run.feed(Event::Motion {
        dx: -100.0,
        dy: 0.0,
    });
    assert!(run.released().is_empty(), "too soon after turning");
    run.wait(SETTLE_AFTER_HOMING);
    for _ in 0..30 {
        run.feed(Event::Motion {
            dx: -100.0,
            dy: 0.0,
        });
    }
    let released = run.released();
    assert_eq!(released.len(), 1);
    let (_, y) = released[0].expect("a place");
    assert!((249.0..=1124.0).contains(&y));
}

#[test]
fn scrolling_adds_up_to_whole_wheel_steps() {
    let mut run = Run::ready();
    run.enter_at(500.0);
    run.sent();
    for _ in 0..3 {
        run.feed(Event::Scroll { dx: 0.0, dy: 7.0 });
    }
    assert_eq!(
        run.sent(),
        vec![Report::Mouse(MouseReport {
            wheel: -1,
            ..MouseReport::default()
        })]
    );
    run.feed(Event::ScrollSteps { dx: 120, dy: -240 });
    assert_eq!(
        run.sent(),
        vec![Report::Mouse(MouseReport {
            wheel: 1,
            pan: 1,
            ..MouseReport::default()
        })]
    );
}

#[test]
fn a_visit_limit_hands_back_even_while_input_keeps_coming() {
    let limit = Duration::from_secs(2);
    let mut run = Run::ready();
    run.pilot.set_visit_limit(Some(limit));
    run.enter_at(500.0);
    let entered = run.now;
    run.feed(Event::Button {
        code: BTN_LEFT,
        pressed: true,
    });
    run.sent();
    while run.pilot.crossing().visiting().is_some() && run.now < entered + limit * 2 {
        run.wait(TICK);
        run.feed(Event::Motion { dx: 5.0, dy: 0.0 });
        assert!(run.visited.len() <= 2);
    }
    assert_eq!(run.left(), Some(Why::Limit));
    assert!(run.sent().contains(&mouse(0, 0)));
    assert_eq!(run.released().len(), 1);
}

#[test]
fn stopping_lets_go_and_hands_back() {
    let mut run = Run::ready();
    run.feed(Event::Stop);
    assert!(run.released().is_empty());
    run.enter_at(500.0);
    run.feed(Event::Key {
        code: KEY_A,
        pressed: true,
    });
    run.sent();
    run.feed(Event::Stop);
    assert_eq!(
        run.sent(),
        vec![Report::Keyboard(KeyboardReport::default())]
    );
    assert_eq!(run.left(), Some(Why::Stopped));
    assert_eq!(run.released().len(), 1);
}

#[test]
fn escape_held_with_hyprland_repeats_comes_home_without_reaching_the_device() {
    let mut run = Run::ready();
    run.enter_at(500.0);
    run.sent();
    let pressed = run.now;
    run.hold_as_hyprland_repeats(ESCAPE, ESCAPE_HOLD * 2);
    assert_eq!(run.left(), Some(Why::EscapeHeld));
    assert!(
        run.now <= pressed + ESCAPE_HOLD + TICK,
        "{:?}",
        run.now - pressed
    );
    assert_eq!(run.released().len(), 1);
    assert!(run.keyboard_sent().is_empty());
}

#[test]
fn a_letter_held_with_hyprland_repeats_stays_down_once_on_the_device() {
    let mut run = Run::ready();
    run.enter_at(500.0);
    run.sent();
    run.hold_as_hyprland_repeats(KEY_A, Duration::from_millis(1500));
    run.key(KEY_A, false);
    run.now += REPEAT_GAP;
    run.feed(Event::Tick);
    let reports = run.keyboard_sent();
    assert_eq!(reports.len(), 2, "{reports:?}");
    assert_eq!(reports[0].keys[0], 0x04);
    assert_eq!(reports[1], KeyboardReport::default());
    assert_eq!(run.pilot.crossing().visiting(), Some(TABLET));
}

#[test]
fn a_quick_double_tap_reaches_the_device_as_two_taps() {
    let mut run = Run::ready();
    run.enter_at(500.0);
    run.sent();
    for _ in 0..2 {
        run.key(KEY_A, true);
        run.now += QUICK_TAP;
        run.key(KEY_A, false);
        run.now += BETWEEN_TAPS;
    }
    assert_eq!(run.keyboard_sent().len(), 4);
}

#[test]
fn a_held_release_is_sent_before_the_next_input() {
    let mut run = Run::ready();
    run.enter_at(500.0);
    run.sent();
    run.key(KEY_A, true);
    assert_eq!(run.keyboard_sent().len(), 1);
    run.now += HYPRLAND_REPEAT_DELAY;
    run.key(KEY_A, false);
    assert!(run.keyboard_sent().is_empty());
    run.feed(Event::Button {
        code: BTN_LEFT,
        pressed: true,
    });
    assert_eq!(
        run.sent(),
        vec![
            Report::Keyboard(KeyboardReport::default()),
            Report::Mouse(MouseReport {
                buttons: 1,
                ..MouseReport::default()
            })
        ]
    );
}

#[test]
fn the_compositor_ending_the_capture_lets_go_on_the_device() {
    let mut run = Run::ready();
    run.enter_at(500.0);
    run.sent();
    run.key(KEY_A, true);
    run.feed(Event::Button {
        code: BTN_LEFT,
        pressed: true,
    });
    run.sent();
    run.feed(Event::Deactivated);
    assert_eq!(
        run.sent(),
        vec![mouse(0, 0), Report::Keyboard(KeyboardReport::default())]
    );
    assert!(run.released().is_empty());
    assert_eq!(run.left(), Some(Why::Compositor));
}

#[test]
fn falling_behind_lets_go_and_hands_back() {
    let mut run = Run::ready();
    run.enter_at(500.0);
    run.sent();
    run.key(KEY_A, true);
    run.sent();
    run.feed(Event::FellBehind);
    assert_eq!(
        run.sent(),
        vec![Report::Keyboard(KeyboardReport::default())]
    );
    assert_eq!(run.released().len(), 1);
    assert_eq!(run.left(), Some(Why::FellBehind));
}
