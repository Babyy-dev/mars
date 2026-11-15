use std::time::Duration;

use tokio::time::Instant;

use super::backlight::Backlight;
use crate::util::py;

const RAMP_STEPS: u32 = 8;
const RAMP_STEP_EVERY: Duration = Duration::from_millis(25);
const STILL_OURS_WITHIN: i64 = 1;

struct Ramp {
    from: i64,
    to: i64,
    steps_done: u32,
    next_at: Instant,
}

impl Ramp {
    fn new(from: i64, to: i64) -> Ramp {
        Ramp {
            from,
            to,
            steps_done: 0,
            next_at: Instant::now() + RAMP_STEP_EVERY,
        }
    }

    fn value_at(&self, step: u32) -> i64 {
        let left = 1.0 - f64::from(step) / f64::from(RAMP_STEPS);
        let eased = 1.0 - left * left;
        py::round(self.from as f64 + (self.to - self.from) as f64 * eased)
    }
}

#[derive(Default)]
pub(super) struct Boost {
    before: Option<i64>,
    last_set: Option<i64>,
    ramp: Option<Ramp>,
}

impl Boost {
    pub(super) fn up(&mut self, backlight: &Backlight) {
        let before = *self.before.get_or_insert(backlight.brightness);
        if before < backlight.max_brightness {
            self.ramp = Some(Ramp::new(backlight.brightness, backlight.max_brightness));
        }
    }

    pub(super) fn down(&mut self, backlight: Option<&Backlight>) {
        let (Some(before), Some(now)) = (self.before.take(), backlight.map(|b| b.brightness))
        else {
            return;
        };
        let untouched = self
            .last_set
            .is_none_or(|last| (now - last).abs() <= STILL_OURS_WITHIN);
        if untouched {
            self.ramp = Some(Ramp::new(now, before));
        }
    }

    #[must_use]
    pub(super) fn is_up(&self) -> bool {
        self.before.is_some()
    }

    #[must_use]
    pub(super) fn next_step_at(&self) -> Option<Instant> {
        self.ramp.as_ref().map(|ramp| ramp.next_at)
    }

    pub(super) fn take_step(&mut self) -> Option<i64> {
        let ramp = self.ramp.as_mut()?;
        ramp.steps_done += 1;
        ramp.next_at += RAMP_STEP_EVERY;
        let value = ramp.value_at(ramp.steps_done);
        if ramp.steps_done >= RAMP_STEPS {
            self.ramp = None;
        }
        self.last_set = Some(value);
        Some(value)
    }
}
