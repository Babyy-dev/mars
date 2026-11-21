use std::collections::VecDeque;
use std::time::Duration;

use super::libinput::RawMove;

const FINGERS: [i32; 2] = [3, 4];
const MM_PER_INCH: f64 = 25.4;
const UNITS_PER_INCH: f64 = 1000.0;
const LIBINPUT_TOUCHPAD_UNACCELERATED_SCALE: f64 = 0.9 * 0.2968;
const MM_PER_UNIT: f64 = MM_PER_INCH / UNITS_PER_INCH / LIBINPUT_TOUCHPAD_UNACCELERATED_SCALE;
const TRAVEL_BEFORE_PICKING_AXIS_MM: f64 = 3.0;
const SPEED_OVER_US: u64 = 80_000;
const SAMPLES_KEPT_US: u64 = 2 * SPEED_OVER_US;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Rise {
    Begin { travel_mm: f64 },
    Move { travel_mm: f64 },
    End { travel_mm: f64, speed_mm_s: f64 },
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Phase {
    #[default]
    PickingAxis,
    Rejected,
    Following,
}

#[derive(Debug, Clone, Copy)]
struct Sample {
    at_us: u64,
    travel_mm: f64,
}

#[derive(Debug, Default)]
pub(super) struct Vertical {
    pub(super) fingers: i32,
    phase: Phase,
    sideways_mm: f64,
    up_mm: f64,
    samples: VecDeque<Sample>,
}

impl Vertical {
    #[must_use]
    pub(super) fn new(fingers: i32, touchpad_off: bool) -> Vertical {
        let phase = if FINGERS.contains(&fingers) && !touchpad_off {
            Phase::PickingAxis
        } else {
            Phase::Rejected
        };
        Vertical {
            fingers,
            phase,
            ..Vertical::default()
        }
    }

    pub(super) fn update(&mut self, raw: RawMove) -> Option<Rise> {
        if self.phase == Phase::Rejected {
            return None;
        }
        self.sideways_mm += raw.dx * MM_PER_UNIT;
        self.up_mm -= raw.dy * MM_PER_UNIT;
        let began = self.phase == Phase::PickingAxis;
        if began {
            if self.sideways_mm.abs().max(self.up_mm.abs()) < TRAVEL_BEFORE_PICKING_AXIS_MM {
                return None;
            }
            if self.up_mm.abs() <= self.sideways_mm.abs() {
                self.phase = Phase::Rejected;
                return None;
            }
            self.phase = Phase::Following;
        }
        self.samples.push_back(Sample {
            at_us: raw.at_us,
            travel_mm: self.up_mm,
        });
        while self
            .samples
            .front()
            .is_some_and(|s| raw.at_us.saturating_sub(s.at_us) > SAMPLES_KEPT_US)
        {
            self.samples.pop_front();
        }
        let travel_mm = self.up_mm;
        Some(if began {
            Rise::Begin { travel_mm }
        } else {
            Rise::Move { travel_mm }
        })
    }

    #[must_use]
    pub(super) fn end(&self) -> Option<Rise> {
        (self.phase == Phase::Following).then(|| Rise::End {
            travel_mm: self.samples.back().map_or(0.0, |s| s.travel_mm),
            speed_mm_s: self.speed(),
        })
    }

    fn speed(&self) -> f64 {
        let Some(last) = self.samples.back() else {
            return 0.0;
        };
        let recent: Vec<&Sample> = self
            .samples
            .iter()
            .filter(|s| last.at_us - s.at_us <= SPEED_OVER_US)
            .collect();
        let (first, last) = if recent.len() >= 2 {
            (recent[0], recent[recent.len() - 1])
        } else if self.samples.len() >= 2 {
            (&self.samples[self.samples.len() - 2], last)
        } else {
            return 0.0;
        };
        if last.at_us <= first.at_us {
            return 0.0;
        }
        let seconds = Duration::from_micros(last.at_us - first.at_us).as_secs_f64();
        (last.travel_mm - first.travel_mm) / seconds
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(dx_mm: f64, up_mm: f64, at_ms: u64) -> RawMove {
        RawMove {
            dx: dx_mm / MM_PER_UNIT,
            dy: -up_mm / MM_PER_UNIT,
            at_us: at_ms * 1000,
        }
    }

    #[test]
    fn four_fingers_up_begin_after_three_mm_and_end_with_their_speed() {
        let mut rise = Vertical::new(4, false);
        assert_eq!(rise.update(step(0.0, 2.0, 0)), None);
        assert!(matches!(
            rise.update(step(0.0, 2.0, 10)),
            Some(Rise::Begin { .. })
        ));
        for t in 2..12 {
            assert!(matches!(
                rise.update(step(0.0, 1.0, t * 10)),
                Some(Rise::Move { .. })
            ));
        }
        let Some(Rise::End {
            travel_mm,
            speed_mm_s,
        }) = rise.end()
        else {
            panic!("a followed rise ends");
        };
        assert!((travel_mm - 14.0).abs() < 1e-9);
        assert!((speed_mm_s - 100.0).abs() < 1e-6);
    }

    #[test]
    fn three_fingers_down_are_followed_too() {
        let mut fall = Vertical::new(3, false);
        assert!(matches!(
            fall.update(step(0.0, -4.0, 0)),
            Some(Rise::Begin { travel_mm }) if (travel_mm + 4.0).abs() < 1e-9
        ));
        assert!(matches!(fall.end(), Some(Rise::End { .. })));
    }

    #[test]
    fn sideways_two_fingers_or_a_switched_off_touchpad_are_not_ours() {
        let mut sideways = Vertical::new(4, false);
        assert_eq!(sideways.update(step(4.0, 1.0, 0)), None);
        assert_eq!(sideways.update(step(0.0, 9.0, 10)), None);
        assert_eq!(sideways.end(), None);
        let mut two = Vertical::new(2, false);
        assert_eq!(two.update(step(0.0, 9.0, 0)), None);
        let mut off = Vertical::new(4, true);
        assert_eq!(off.update(step(0.0, 9.0, 0)), None);
    }
}
