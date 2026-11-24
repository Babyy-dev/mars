use std::time::Duration;
use std::time::Instant;

use mars_link_pointer::Display;
use mars_link_pointer::Edge;
use mars_link_pointer::Event;
use mars_link_pointer::Pilot;
use mars_link_pointer::Rect;
use mars_link_pointer::Shown;
use mars_link_pointer::Side;
use mars_link_pointer::Visited;
use mars_link_pointer::Why;
use mars_link_pointer::crossing::ESCAPE_HOLD;
use mars_link_pointer::crossing::LANDING_INSIDE_LAYOUT_PX;
use mars_link_pointer::crossing::PX_PER_HID_UNIT;
use mars_link_pointer::crossing::READER_SILENCE;
use mars_link_pointer::crossing::SETTLE_AFTER_HOMING;
use mars_link_pointer::keys::ESCAPE;
use mars_link_pointer::pilot::CaptureControl;
use mars_link_pointer::pilot::HidSink;
use mars_link_pointer::report::LARGEST_MOVE;
use mars_link_pointer::report::MouseReport;
use mars_link_pointer::report::Report;

const TABLET: &str = "tablet";
const PHONE: &str = "phone";
const TICK: Duration = Duration::from_millis(100);
const BTN_LEFT: u32 = 0x110;
const STEP_PX: f64 = 50.0;
const MOST_STEPS: usize = 60;

const LAPTOP: Rect = Rect {
    x: 0,
    y: 0,
    width: 1800,
    height: 1125,
};
const TABLET_PLACE: Rect = Rect {
    x: 1800,
    y: 249,
    width: 1400,
    height: 876,
};
const PHONE_PLACE: Rect = Rect {
    x: 3200,
    y: 300,
    width: 400,
    height: 800,
};
const TABLET_OUTPUT: Rect = Rect {
    x: 1800,
    y: 249,
    width: 1500,
    height: 1000,
};
const LAPTOP_RIGHT: Edge = Edge {
    side: Side::Right,
    across: 1800,
    from: 249,
    to: 1124,
};
const OUTPUT_RIGHT: Edge = Edge {
    side: Side::Right,
    across: 3300,
    from: 307,
    to: 1220,
};
const FAR_PHONE: &str = "far-phone";
const FAR_PHONE_PLACE: Rect = Rect {
    x: 3600,
    y: 300,
    width: 400,
    height: 800,
};

#[derive(Default)]
struct Sink {
    sent: Vec<(String, Report)>,
}

impl HidSink for Sink {
    fn send(&mut self, device: &str, report: Report) -> bool {
        self.sent.push((device.to_owned(), report));
        true
    }
}

#[derive(Default)]
struct Capture {
    released: Vec<Option<(f64, f64)>>,
}

impl CaptureControl for Capture {
    fn release(&mut self, cursor: Option<(f64, f64)>) {
        self.released.push(cursor);
    }
}

struct Run {
    pilot: Pilot<Sink, Capture>,
    now: Instant,
    visited: Vec<Visited>,
}

fn tablet_display() -> Display {
    Display::new(2800, 1752, 0, 320).expect("valid")
}

fn phone_display() -> Display {
    Display::new(1080, 2160, 0, 420).expect("valid")
}

fn mouse(dx: i16, dy: i16) -> Report {
    Report::Mouse(MouseReport {
        dx,
        dy,
        ..MouseReport::default()
    })
}

impl Run {
    fn new() -> Run {
        let mut run = Run {
            pilot: Pilot::new(Sink::default(), Capture::default(), None),
            now: Instant::now(),
            visited: Vec::new(),
        };
        run.feed(Event::Screens {
            screens: vec![LAPTOP],
        });
        run
    }

    fn chain() -> Run {
        let mut run = Run::new();
        run.ready(TABLET, tablet_display(), TABLET_PLACE);
        run.ready(PHONE, phone_display(), PHONE_PLACE);
        run
    }

    fn ready(&mut self, device: &str, display: Display, place: Rect) {
        self.feed(Event::Display {
            device: device.into(),
            display,
        });
        self.feed(Event::Placed {
            device: device.into(),
            place: Some(place),
        });
        self.feed(Event::Listening {
            device: device.into(),
            listening: true,
        });
    }

    fn feed(&mut self, event: Event) {
        let visited = self.pilot.handle(self.now, event);
        self.visited.extend(visited);
    }

    fn enter_tablet_at(&mut self, y: f64) {
        self.feed(Event::Entered {
            device: TABLET.into(),
            edge: LAPTOP_RIGHT,
            cursor: (1799.0, y),
        });
        self.settle();
    }

    fn settle(&mut self) {
        self.now += SETTLE_AFTER_HOMING;
        self.feed(Event::ReaderAlive);
    }

    fn push(&mut self, dx: f64, dy: f64, steps: usize) {
        for _ in 0..steps {
            self.feed(Event::Motion {
                dx: dx * STEP_PX,
                dy: dy * STEP_PX,
            });
        }
    }

    fn push_off(&mut self, dx: f64, dy: f64) {
        let holder = self.holder().map(str::to_owned);
        for _ in 0..MOST_STEPS {
            if self.holder() != holder.as_deref() {
                return;
            }
            self.push(dx, dy, 1);
        }
    }

    fn reach(&mut self, devices: &[&str]) {
        let devices = devices.iter().map(|device| (*device).to_owned());
        let visited = self.pilot.set_reachable(self.now, devices);
        self.visited.extend(visited);
    }

    fn enter_phone_through_the_output(&mut self) {
        self.feed(Event::Shown {
            device: TABLET.into(),
            shown: Some(Shown {
                place: TABLET_PLACE,
                output: TABLET_OUTPUT,
            }),
        });
        self.feed(Event::Entered {
            device: PHONE.into(),
            edge: OUTPUT_RIGHT,
            cursor: (3299.0, 700.0),
        });
        assert_eq!(self.holder(), Some(PHONE));
    }

    fn holder(&self) -> Option<&str> {
        self.pilot.crossing().visiting()
    }

    fn sent_to(&mut self, device: &str) -> Vec<Report> {
        let sent = std::mem::take(&mut self.pilot.sink().sent);
        sent.into_iter()
            .filter(|(to, _)| to == device)
            .map(|(_, report)| report)
            .collect()
    }

    fn released(&mut self) -> Vec<Option<(f64, f64)>> {
        self.pilot.capture().released.drain(..).collect()
    }

    fn visited(&mut self) -> Vec<Visited> {
        self.visited.drain(..).collect()
    }
}

#[test]
fn the_pointer_hops_out_to_the_phone_and_walks_back_one_device_at_a_time() {
    let mut run = Run::chain();
    run.enter_tablet_at(500.0);
    run.visited();
    run.pilot.sink().sent.clear();
    run.push_off(1.0, 0.0);
    assert_eq!(run.holder(), Some(PHONE));
    assert_eq!(
        run.visited(),
        vec![
            Visited::Left(TABLET.into(), Why::Hopped),
            Visited::Arrived(PHONE.into())
        ]
    );
    assert!(run.released().is_empty(), "a hop keeps the capture");
    let homed = run.sent_to(PHONE);
    assert_eq!(homed[0], mouse(-LARGEST_MOVE, -LARGEST_MOVE));
    let Report::Mouse(onto) = homed[1] else {
        panic!("a mouse report");
    };
    let y = f64::from(onto.dy) * PX_PER_HID_UNIT;
    assert_eq!(onto.dx, 0);
    assert!((y - (500.0 - 300.0) * 2.7).abs() < 4.0, "landed at {y}");

    run.settle();
    run.push_off(-1.0, 0.0);
    assert_eq!(run.holder(), Some(TABLET));
    assert_eq!(
        run.visited(),
        vec![
            Visited::Left(PHONE.into(), Why::Hopped),
            Visited::Arrived(TABLET.into())
        ]
    );
    let Report::Mouse(back) = run.sent_to(TABLET)[1] else {
        panic!("a mouse report");
    };
    let x = f64::from(back.dx) * PX_PER_HID_UNIT;
    assert!((x - 2799.0).abs() < PX_PER_HID_UNIT, "back at x {x}");

    run.settle();
    run.push_off(-1.0, 0.0);
    assert_eq!(run.holder(), None);
    let [Some((x, y))] = run.released()[..] else {
        panic!("one release with a place");
    };
    assert!((x - (1799.0 - LANDING_INSIDE_LAYOUT_PX)).abs() < f64::EPSILON);
    assert!((y - 500.0).abs() < 3.0, "home at {y}");
    assert_eq!(
        run.visited(),
        vec![Visited::Left(TABLET.into(), Why::PushedBack)]
    );
}

#[test]
fn pushing_where_nothing_is_keeps_the_pointer_on_the_device() {
    let mut run = Run::chain();
    run.enter_tablet_at(1110.0);
    run.push(1.0, 0.0, 40);
    run.push(0.0, 1.0, 20);
    assert_eq!(run.holder(), Some(TABLET));
    run.push(-1.0, 0.0, 1);
    run.push(0.0, -1.0, 40);
    assert_eq!(run.holder(), Some(TABLET));
    run.push(0.0, 1.0, 10);
    assert_eq!(run.holder(), Some(TABLET));
    assert!(run.released().is_empty());
    run.push(1.0, 0.0, 2);
    assert_eq!(run.holder(), Some(PHONE));
}

#[test]
fn a_phone_that_is_not_ready_or_not_shared_is_a_wall() {
    let mut run = Run::chain();
    run.feed(Event::Listening {
        device: PHONE.into(),
        listening: false,
    });
    run.enter_tablet_at(500.0);
    run.push(1.0, 0.0, 40);
    assert_eq!(run.holder(), Some(TABLET));

    let mut run = Run::chain();
    run.reach(&[TABLET]);
    run.enter_tablet_at(500.0);
    run.push(1.0, 0.0, 40);
    assert_eq!(run.holder(), Some(TABLET));
    run.reach(&[TABLET, PHONE]);
    run.push(1.0, 0.0, 1);
    assert_eq!(run.holder(), Some(PHONE));
}

#[test]
fn a_safety_net_on_the_second_device_lets_go_and_hands_back_to_the_laptop() {
    let mut run = Run::chain();
    run.enter_tablet_at(500.0);
    run.push(1.0, 0.0, 40);
    assert_eq!(run.holder(), Some(PHONE));
    run.feed(Event::Button {
        code: BTN_LEFT,
        pressed: true,
    });
    run.sent_to(PHONE);
    run.visited();
    for _ in 0..=READER_SILENCE.as_millis() / TICK.as_millis() {
        run.now += TICK;
        run.feed(Event::Tick);
    }
    assert_eq!(run.holder(), None);
    assert_eq!(
        run.visited(),
        vec![Visited::Left(PHONE.into(), Why::ReaderSilent)]
    );
    assert_eq!(run.sent_to(PHONE), vec![mouse(0, 0)]);
    let [Some((x, y))] = run.released()[..] else {
        panic!("one release with a place");
    };
    assert!((x - (1799.0 - LANDING_INSIDE_LAYOUT_PX)).abs() < f64::EPSILON);
    assert!((249.0..=1124.0).contains(&y));
}

#[test]
fn a_phone_beside_a_tablet_used_as_a_screen_enters_and_leaves_through_its_output() {
    let mut run = Run::new();
    run.ready(PHONE, phone_display(), PHONE_PLACE);
    run.feed(Event::Screens {
        screens: vec![LAPTOP, TABLET_OUTPUT],
    });
    run.feed(Event::Shown {
        device: TABLET.into(),
        shown: Some(Shown {
            place: TABLET_PLACE,
            output: TABLET_OUTPUT,
        }),
    });
    run.feed(Event::Entered {
        device: PHONE.into(),
        edge: OUTPUT_RIGHT,
        cursor: (3299.0, 700.0),
    });
    assert_eq!(run.holder(), Some(PHONE));
    let Report::Mouse(onto) = run.sent_to(PHONE)[1] else {
        panic!("a mouse report");
    };
    let on_place = 249.0 + (700.0 - 249.0) * 876.0 / 1000.0;
    let y = f64::from(onto.dy) * PX_PER_HID_UNIT;
    assert!((y - (on_place - 300.0) * 2.7).abs() < 4.0, "landed at {y}");

    run.settle();
    run.push(-1.0, 0.0, 2);
    assert_eq!(run.holder(), None);
    let [Some((x, y))] = run.released()[..] else {
        panic!("one release with a place");
    };
    assert!((x - (3299.0 - LANDING_INSIDE_LAYOUT_PX)).abs() < f64::EPSILON);
    assert!((y - 700.0).abs() < 3.0, "back on the output at {y}");
}

#[test]
fn a_phone_whose_way_back_goes_away_hands_back_at_once() {
    let cuts = [
        Event::Listening {
            device: TABLET.into(),
            listening: false,
        },
        Event::LinkLost {
            device: TABLET.into(),
        },
        Event::Placed {
            device: TABLET.into(),
            place: None,
        },
    ];
    for cut in cuts.into_iter().map(Some).chain([None]) {
        let mut run = Run::chain();
        run.enter_tablet_at(500.0);
        run.push_off(1.0, 0.0);
        assert_eq!(run.holder(), Some(PHONE));
        run.visited();
        run.feed(Event::Listening {
            device: "elsewhere".into(),
            listening: false,
        });
        assert_eq!(run.holder(), Some(PHONE), "a way back is still there");
        match cut {
            Some(cut) => run.feed(cut),
            None => run.reach(&[PHONE]),
        }
        assert_eq!(run.holder(), None);
        assert_eq!(
            run.visited(),
            vec![Visited::Left(PHONE.into(), Why::Stranded)]
        );
        let [Some((x, y))] = run.released()[..] else {
            panic!("one release with a place");
        };
        assert!((x - (1799.0 - LANDING_INSIDE_LAYOUT_PX)).abs() < f64::EPSILON);
        assert!((y - 500.0).abs() < 3.0, "home at {y}");
    }

    let mut run = Run::new();
    run.ready(PHONE, phone_display(), PHONE_PLACE);
    run.feed(Event::Screens {
        screens: vec![LAPTOP, TABLET_OUTPUT],
    });
    run.enter_phone_through_the_output();
    run.feed(Event::Screens {
        screens: vec![LAPTOP],
    });
    assert_eq!(run.holder(), None);
    assert_eq!(
        run.visited(),
        vec![
            Visited::Arrived(PHONE.into()),
            Visited::Left(PHONE.into(), Why::Stranded)
        ]
    );
}

#[test]
fn a_push_into_a_wall_is_forgotten_once_the_pointer_slides_along_it() {
    let mut run = Run::chain();
    run.enter_tablet_at(1110.0);
    run.push(1.0, 0.0, 40);
    assert_eq!(run.holder(), Some(TABLET));
    for _ in 0..10 {
        run.feed(Event::Motion { dx: 0.0, dy: -10.0 });
    }
    assert_eq!(run.holder(), Some(TABLET), "no hop without a push right");
    run.push(0.5, 0.0, 1);
    assert_eq!(
        run.holder(),
        Some(TABLET),
        "a fresh push starts from nothing"
    );
    run.push(1.0, 0.0, 1);
    assert_eq!(run.holder(), Some(PHONE));
}

#[test]
fn an_output_that_is_not_a_screen_is_no_way_back() {
    let mut run = Run::new();
    run.ready(PHONE, phone_display(), PHONE_PLACE);
    run.enter_phone_through_the_output();
    run.settle();
    run.push(-1.0, 0.0, 4);
    assert_eq!(run.holder(), Some(PHONE));
    assert!(run.released().is_empty());
    run.feed(Event::Screens {
        screens: vec![LAPTOP, TABLET_OUTPUT],
    });
    assert_eq!(run.holder(), Some(PHONE));
    run.push(-1.0, 0.0, 1);
    assert_eq!(run.holder(), None);
    let [Some((x, _))] = run.released()[..] else {
        panic!("one release with a place");
    };
    assert!((x - (3299.0 - LANDING_INSIDE_LAYOUT_PX)).abs() < f64::EPSILON);
}

#[test]
fn a_safety_net_after_entering_through_an_output_and_hopping_lands_on_the_output() {
    let mut run = Run::new();
    run.ready(PHONE, phone_display(), PHONE_PLACE);
    run.ready(FAR_PHONE, phone_display(), FAR_PHONE_PLACE);
    run.feed(Event::Screens {
        screens: vec![LAPTOP, TABLET_OUTPUT],
    });
    run.enter_phone_through_the_output();
    run.settle();
    run.push_off(1.0, 0.0);
    assert_eq!(run.holder(), Some(FAR_PHONE));
    for _ in 0..=READER_SILENCE.as_millis() / TICK.as_millis() {
        run.now += TICK;
        run.feed(Event::Tick);
    }
    assert_eq!(run.holder(), None);
    let [Some((x, y))] = run.released()[..] else {
        panic!("one release with a place");
    };
    assert!((x - (3299.0 - LANDING_INSIDE_LAYOUT_PX)).abs() < f64::EPSILON);
    assert!((y - 700.0).abs() < 3.0, "back on the output at {y}");
}

#[test]
fn a_held_escape_is_let_go_on_a_hop() {
    let mut run = Run::chain();
    run.enter_tablet_at(500.0);
    run.feed(Event::Key {
        code: ESCAPE,
        pressed: true,
    });
    run.push_off(1.0, 0.0);
    assert_eq!(run.holder(), Some(PHONE));
    run.sent_to(PHONE);
    run.feed(Event::Key {
        code: ESCAPE,
        pressed: false,
    });
    run.now += TICK;
    run.feed(Event::ReaderAlive);
    run.feed(Event::Tick);
    let keys: Vec<Report> = run
        .sent_to(PHONE)
        .into_iter()
        .filter(|report| matches!(report, Report::Keyboard(_)))
        .collect();
    assert!(keys.is_empty(), "sent {keys:?}");

    let mut run = Run::chain();
    run.enter_tablet_at(500.0);
    run.feed(Event::Key {
        code: ESCAPE,
        pressed: true,
    });
    run.push_off(1.0, 0.0);
    let started = run.now;
    while run.now.duration_since(started) <= ESCAPE_HOLD {
        run.now += TICK;
        run.feed(Event::ReaderAlive);
        run.feed(Event::Motion { dx: 0.0, dy: 1.0 });
        run.feed(Event::Tick);
    }
    assert_eq!(run.holder(), Some(PHONE));
}
