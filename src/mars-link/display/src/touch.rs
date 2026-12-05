use std::time::Duration;
use std::time::Instant;

use serde::Deserialize;

use crate::pen::PenSample;

pub const TAP_SLOP: f64 = 0.012;
pub const PRESS_AFTER: Duration = Duration::from_millis(150);
pub const TWO_FINGER_TAP: Duration = Duration::from_millis(300);
const PRIMARY: u32 = 1;
const SECONDARY: u32 = 2;
const TERTIARY: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Spot {
    pub x: f64,
    pub y: f64,
}

impl Spot {
    fn clamped(self) -> Spot {
        Spot {
            x: self.x.clamp(0.0, 1.0),
            y: self.y.clamp(0.0, 1.0),
        }
    }

    fn distance(self, other: Spot) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }

    fn midpoint(self, other: Spot) -> Spot {
        Spot {
            x: f64::midpoint(self.x, other.x),
            y: f64::midpoint(self.y, other.y),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Contact {
    pub id: i64,
    pub x: f64,
    pub y: f64,
}

impl Contact {
    fn spot(self) -> Spot {
        Spot {
            x: self.x,
            y: self.y,
        }
        .clamped()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    #[default]
    Finger,
    Stylus,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Wheel {
    #[serde(default)]
    pub dx: f64,
    #[serde(default)]
    pub dy: f64,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct Input {
    #[serde(default)]
    pub touch: Option<Vec<Contact>>,
    #[serde(default)]
    pub tool: Tool,
    #[serde(default)]
    pub cancel: bool,
    #[serde(default)]
    pub pointer: Option<Spot>,
    #[serde(default)]
    pub buttons: u32,
    #[serde(default)]
    pub wheel: Option<Wheel>,
    #[serde(default)]
    pub pen: Option<PenSample>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Act {
    Move(Spot),
    Press(Button),
    Release(Button),
    Scroll { dx: f64, dy: f64 },
    Wheel { dx: f64, dy: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Touching {
    id: i64,
    down: Spot,
    at: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Scrolling {
    last: Spot,
    first: Spot,
    at: Instant,
    travelled: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Gesture {
    Idle,
    Touching(Touching),
    Dragging { id: i64 },
    Scrolling(Scrolling),
    Lifting,
}

#[derive(Debug)]
pub struct Gestures {
    gesture: Gesture,
    buttons: u32,
    spot: Option<Spot>,
}

impl Default for Gestures {
    fn default() -> Self {
        Gestures {
            gesture: Gesture::Idle,
            buttons: 0,
            spot: None,
        }
    }
}

impl Gestures {
    pub fn act(&mut self, input: Input, now: Instant) -> Vec<Act> {
        let acts = self.acts(input, now);
        self.placed(acts)
    }

    pub fn stop(&mut self) -> Vec<Act> {
        let mut acts = Vec::new();
        if matches!(self.gesture, Gesture::Dragging { .. }) {
            acts.push(Act::Release(Button::Left));
        }
        self.press_buttons(0, &mut acts);
        acts.dedup();
        self.gesture = Gesture::Idle;
        self.placed(acts)
    }

    fn placed(&mut self, acts: Vec<Act>) -> Vec<Act> {
        let mut placed = Vec::with_capacity(acts.len() + 1);
        let mut moved = false;
        for act in acts {
            match act {
                Act::Move(spot) => {
                    self.spot = Some(spot);
                    moved = true;
                }
                _ if moved => {}
                _ => {
                    if let Some(spot) = self.spot {
                        placed.push(Act::Move(spot));
                    }
                    moved = true;
                }
            }
            placed.push(act);
        }
        placed
    }

    fn acts(&mut self, input: Input, now: Instant) -> Vec<Act> {
        let mut acts = Vec::new();
        if let Some(contacts) = input.touch {
            if input.cancel {
                self.cancel(&mut acts);
            } else {
                self.touched(contacts, input.tool, now, &mut acts);
            }
        }
        if let Some(spot) = input.pointer {
            acts.push(Act::Move(spot.clamped()));
            self.press_buttons(input.buttons, &mut acts);
        }
        if let Some(wheel) = input.wheel {
            acts.push(Act::Wheel {
                dx: wheel.dx,
                dy: -wheel.dy,
            });
        }
        acts
    }

    fn cancel(&mut self, acts: &mut Vec<Act>) {
        if matches!(self.gesture, Gesture::Dragging { .. }) {
            acts.push(Act::Release(Button::Left));
        }
        self.gesture = Gesture::Idle;
    }

    fn touched(
        &mut self,
        mut contacts: Vec<Contact>,
        tool: Tool,
        now: Instant,
        acts: &mut Vec<Act>,
    ) {
        contacts.sort_by_key(|contact| contact.id);
        self.gesture = match self.gesture {
            Gesture::Idle => started(&contacts, tool, now, acts),
            Gesture::Touching(touch) => touching(&contacts, touch, now, acts),
            Gesture::Dragging { id } => dragging(&contacts, id, acts),
            Gesture::Scrolling(scroll) => scrolling(&contacts, scroll, now, acts),
            Gesture::Lifting if contacts.is_empty() => Gesture::Idle,
            Gesture::Lifting => Gesture::Lifting,
        };
    }

    fn press_buttons(&mut self, buttons: u32, acts: &mut Vec<Act>) {
        for (mask, button) in [
            (PRIMARY, Button::Left),
            (SECONDARY, Button::Right),
            (TERTIARY, Button::Middle),
        ] {
            let was = self.buttons & mask != 0;
            let is = buttons & mask != 0;
            if is && !was {
                acts.push(Act::Press(button));
            } else if was && !is {
                acts.push(Act::Release(button));
            }
        }
        self.buttons = buttons;
    }
}

fn pair_midpoint(contacts: &[Contact]) -> Option<Spot> {
    match contacts {
        [first, second, ..] => Some(first.spot().midpoint(second.spot())),
        _ => None,
    }
}

fn started(contacts: &[Contact], tool: Tool, now: Instant, acts: &mut Vec<Act>) -> Gesture {
    if let Some(middle) = pair_midpoint(contacts) {
        return Gesture::Scrolling(Scrolling {
            last: middle,
            first: contacts[0].spot(),
            at: now,
            travelled: 0.0,
        });
    }
    let Some(&contact) = contacts.first() else {
        return Gesture::Idle;
    };
    acts.push(Act::Move(contact.spot()));
    if tool == Tool::Stylus {
        acts.push(Act::Press(Button::Left));
        return Gesture::Dragging { id: contact.id };
    }
    Gesture::Touching(Touching {
        id: contact.id,
        down: contact.spot(),
        at: now,
    })
}

fn lifted(contacts: &[Contact]) -> Gesture {
    if contacts.is_empty() {
        Gesture::Idle
    } else {
        Gesture::Lifting
    }
}

fn touching(contacts: &[Contact], touch: Touching, now: Instant, acts: &mut Vec<Act>) -> Gesture {
    if let Some(middle) = pair_midpoint(contacts) {
        return Gesture::Scrolling(Scrolling {
            last: middle,
            first: touch.down,
            at: touch.at,
            travelled: 0.0,
        });
    }
    let Some(contact) = contacts.iter().find(|contact| contact.id == touch.id) else {
        acts.extend([Act::Press(Button::Left), Act::Release(Button::Left)]);
        return lifted(contacts);
    };
    let moved = contact.spot().distance(touch.down) > TAP_SLOP;
    if !moved && now.duration_since(touch.at) < PRESS_AFTER {
        return Gesture::Touching(touch);
    }
    acts.extend([Act::Press(Button::Left), Act::Move(contact.spot())]);
    Gesture::Dragging { id: touch.id }
}

fn dragging(contacts: &[Contact], id: i64, acts: &mut Vec<Act>) -> Gesture {
    if let Some(contact) = contacts.iter().find(|contact| contact.id == id) {
        acts.push(Act::Move(contact.spot()));
        return Gesture::Dragging { id };
    }
    acts.push(Act::Release(Button::Left));
    lifted(contacts)
}

fn scrolling(
    contacts: &[Contact],
    scroll: Scrolling,
    now: Instant,
    acts: &mut Vec<Act>,
) -> Gesture {
    if let Some(middle) = pair_midpoint(contacts) {
        let (dx, dy) = (middle.x - scroll.last.x, middle.y - scroll.last.y);
        if dx != 0.0 || dy != 0.0 {
            acts.extend([Act::Move(middle), Act::Scroll { dx: -dx, dy: -dy }]);
        }
        return Gesture::Scrolling(Scrolling {
            last: middle,
            travelled: scroll.travelled + dx.hypot(dy),
            ..scroll
        });
    }
    let tapped = scroll.travelled <= TAP_SLOP && now.duration_since(scroll.at) < TWO_FINGER_TAP;
    if contacts.is_empty() && tapped {
        acts.extend([
            Act::Move(scroll.first),
            Act::Press(Button::Right),
            Act::Release(Button::Right),
        ]);
    }
    lifted(contacts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(points: &[(i64, f64, f64)]) -> Input {
        Input {
            touch: Some(
                points
                    .iter()
                    .map(|&(id, x, y)| Contact { id, x, y })
                    .collect(),
            ),
            ..Input::default()
        }
    }

    fn at(x: f64, y: f64) -> Act {
        Act::Move(Spot { x, y })
    }

    #[test]
    fn a_tap_clicks_where_the_finger_landed() {
        let now = Instant::now();
        let mut gestures = Gestures::default();
        assert_eq!(
            gestures.act(touch(&[(0, 0.5, 0.5)]), now),
            vec![at(0.5, 0.5)]
        );
        assert_eq!(
            gestures.act(touch(&[]), now + Duration::from_millis(80)),
            vec![
                at(0.5, 0.5),
                Act::Press(Button::Left),
                Act::Release(Button::Left)
            ]
        );
    }

    #[test]
    fn a_moving_finger_drags_from_where_it_landed() {
        let now = Instant::now();
        let mut gestures = Gestures::default();
        gestures.act(touch(&[(0, 0.2, 0.2)]), now);
        assert_eq!(
            gestures.act(touch(&[(0, 0.3, 0.2)]), now),
            vec![at(0.2, 0.2), Act::Press(Button::Left), at(0.3, 0.2)]
        );
        assert_eq!(
            gestures.act(touch(&[(0, 0.4, 0.2)]), now),
            vec![at(0.4, 0.2)]
        );
        assert_eq!(
            gestures.act(touch(&[]), now),
            vec![at(0.4, 0.2), Act::Release(Button::Left)]
        );
    }

    #[test]
    fn a_finger_held_still_presses_after_a_moment() {
        let now = Instant::now();
        let mut gestures = Gestures::default();
        gestures.act(touch(&[(0, 0.2, 0.2)]), now);
        assert!(gestures.act(touch(&[(0, 0.201, 0.2)]), now).is_empty());
        assert_eq!(
            gestures.act(touch(&[(0, 0.201, 0.2)]), now + PRESS_AFTER),
            vec![at(0.2, 0.2), Act::Press(Button::Left), at(0.201, 0.2)]
        );
    }

    #[test]
    fn two_fingers_scroll_the_content_with_them_without_clicking() {
        let now = Instant::now();
        let mut gestures = Gestures::default();
        gestures.act(touch(&[(0, 0.4, 0.5)]), now);
        assert!(
            gestures
                .act(touch(&[(0, 0.4, 0.5), (1, 0.6, 0.5)]), now)
                .is_empty()
        );
        let acts = gestures.act(touch(&[(0, 0.4, 0.4), (1, 0.6, 0.4)]), now);
        let [Act::Move(spot), Act::Scroll { dx, dy }] = acts[..] else {
            panic!("{acts:?}");
        };
        assert!((spot.x - 0.5).abs() < 1e-9 && (spot.y - 0.4).abs() < 1e-9);
        assert!(dx.abs() < 1e-9 && (dy - 0.1).abs() < 1e-9);
        assert!(gestures.act(touch(&[(1, 0.6, 0.4)]), now).is_empty());
        assert!(gestures.act(touch(&[]), now).is_empty());
    }

    #[test]
    fn a_two_finger_tap_is_a_right_click() {
        let now = Instant::now();
        let mut gestures = Gestures::default();
        gestures.act(touch(&[(0, 0.4, 0.5), (1, 0.6, 0.5)]), now);
        assert_eq!(
            gestures.act(touch(&[]), now + Duration::from_millis(120)),
            vec![
                at(0.4, 0.5),
                Act::Press(Button::Right),
                Act::Release(Button::Right)
            ]
        );
    }

    #[test]
    fn a_pen_presses_at_once_and_a_cancel_lets_go() {
        let now = Instant::now();
        let mut gestures = Gestures::default();
        let pen = Input {
            tool: Tool::Stylus,
            ..touch(&[(0, 0.1, 0.9)])
        };
        assert_eq!(
            gestures.act(pen, now),
            vec![at(0.1, 0.9), Act::Press(Button::Left)]
        );
        let cancel = Input {
            cancel: true,
            ..touch(&[])
        };
        assert_eq!(
            gestures.act(cancel, now),
            vec![at(0.1, 0.9), Act::Release(Button::Left)]
        );
    }

    #[test]
    fn a_mouse_moves_and_clicks_by_its_button_mask() {
        let now = Instant::now();
        let mut gestures = Gestures::default();
        let moved = |x: f64, buttons: u32| Input {
            pointer: Some(Spot { x, y: 0.5 }),
            buttons,
            ..Input::default()
        };
        assert_eq!(gestures.act(moved(1.4, 0), now), vec![at(1.0, 0.5)]);
        assert_eq!(
            gestures.act(moved(0.5, PRIMARY | SECONDARY), now),
            vec![
                at(0.5, 0.5),
                Act::Press(Button::Left),
                Act::Press(Button::Right)
            ]
        );
        assert_eq!(
            gestures.act(moved(0.5, SECONDARY), now),
            vec![at(0.5, 0.5), Act::Release(Button::Left)]
        );
    }

    #[test]
    fn the_wheel_turns_android_up_into_wayland_up() {
        let mut gestures = Gestures::default();
        let input: Input = serde_json::from_str(r#"{"wheel": {"dx": 0, "dy": 1}}"#).expect("json");
        assert_eq!(
            gestures.act(input, Instant::now()),
            vec![Act::Wheel { dx: 0.0, dy: -1.0 }]
        );
    }

    #[test]
    fn every_click_and_scroll_lands_on_the_last_spot_first() {
        let now = Instant::now();
        let mut gestures = Gestures::default();
        gestures.act(touch(&[(0, 0.5, 0.5)]), now);
        assert_eq!(
            gestures.act(touch(&[]), now + Duration::from_millis(80)),
            vec![
                at(0.5, 0.5),
                Act::Press(Button::Left),
                Act::Release(Button::Left)
            ]
        );
        let wheel: Input = serde_json::from_str(r#"{"wheel": {"dx": 0, "dy": 1}}"#).expect("json");
        assert_eq!(
            gestures.act(wheel, now),
            vec![at(0.5, 0.5), Act::Wheel { dx: 0.0, dy: -1.0 }]
        );
        gestures.act(touch(&[(0, 0.2, 0.2)]), now);
        assert_eq!(
            gestures.act(touch(&[(0, 0.3, 0.2)]), now),
            vec![at(0.2, 0.2), Act::Press(Button::Left), at(0.3, 0.2)]
        );
        assert_eq!(
            gestures.act(touch(&[]), now),
            vec![at(0.3, 0.2), Act::Release(Button::Left)]
        );
    }

    #[test]
    fn stopping_mid_drag_lets_every_button_go_where_the_pointer_is() {
        let now = Instant::now();
        let mut gestures = Gestures::default();
        assert!(gestures.stop().is_empty());
        gestures.act(touch(&[(0, 0.2, 0.2)]), now);
        gestures.act(touch(&[(0, 0.4, 0.2)]), now);
        assert_eq!(
            gestures.stop(),
            vec![at(0.4, 0.2), Act::Release(Button::Left)]
        );
        assert!(gestures.stop().is_empty());
        let mouse = Input {
            pointer: Some(Spot { x: 0.7, y: 0.7 }),
            buttons: PRIMARY | SECONDARY,
            ..Input::default()
        };
        gestures.act(mouse, now);
        assert_eq!(
            gestures.stop(),
            vec![
                at(0.7, 0.7),
                Act::Release(Button::Left),
                Act::Release(Button::Right)
            ]
        );
    }

    #[test]
    fn packets_read_as_the_contract_writes_them() {
        let input: Input = serde_json::from_str(
            r#"{"touch": [{"id": 3, "x": 0.25, "y": 0.75}], "tool": "stylus"}"#,
        )
        .expect("json");
        assert_eq!(input.tool, Tool::Stylus);
        assert_eq!(input.touch.map(|contacts| contacts.len()), Some(1));
        let cancel: Input =
            serde_json::from_str(r#"{"touch": [], "tool": "finger", "cancel": true}"#)
                .expect("json");
        assert!(cancel.cancel);
    }
}
