use std::collections::VecDeque;
use std::time::Duration;

use rustix::time::ClockId;
use rustix::time::clock_gettime;

const WINDOW: usize = 16;
const GOOD_ROUND_TRIP_SLACK: Duration = Duration::from_millis(1);
const NANOS_PER_SECOND: u64 = 1_000_000_000;

#[must_use]
pub fn monotonic_ns() -> u64 {
    let now = clock_gettime(ClockId::Monotonic);
    let seconds = u64::try_from(now.tv_sec).unwrap_or_default();
    let nanos = u64::try_from(now.tv_nsec).unwrap_or_default();
    seconds * NANOS_PER_SECOND + nanos
}

#[derive(Clone, Copy, Debug)]
struct Exchange {
    round_trip_ns: i64,
    offset_ns: i64,
}

#[derive(Debug, Default)]
pub struct ClockSync {
    exchanges: VecDeque<Exchange>,
}

impl ClockSync {
    pub fn answered(&mut self, sent_ns: u64, device_ns: u64, back_ns: u64) {
        let (Ok(sent), Ok(device), Ok(back)) = (
            i64::try_from(sent_ns),
            i64::try_from(device_ns),
            i64::try_from(back_ns),
        ) else {
            return;
        };
        let Some(round_trip_ns) = back.checked_sub(sent).filter(|trip| *trip >= 0) else {
            return;
        };
        if self.exchanges.len() == WINDOW {
            self.exchanges.pop_front();
        }
        self.exchanges.push_back(Exchange {
            round_trip_ns,
            offset_ns: device - (sent + round_trip_ns / 2),
        });
    }

    #[must_use]
    pub fn offset_ns(&self) -> Option<i64> {
        let fastest = self
            .exchanges
            .iter()
            .map(|exchange| exchange.round_trip_ns)
            .min()?;
        let slack = (fastest / 2).max(i64::try_from(GOOD_ROUND_TRIP_SLACK.as_nanos()).ok()?);
        let mut good: Vec<i64> = self
            .exchanges
            .iter()
            .filter(|exchange| exchange.round_trip_ns <= fastest + slack)
            .map(|exchange| exchange.offset_ns)
            .collect();
        good.sort_unstable();
        good.get(good.len() / 2).copied()
    }

    #[must_use]
    pub fn round_trip(&self) -> Option<Duration> {
        let fastest = self
            .exchanges
            .iter()
            .map(|exchange| exchange.round_trip_ns)
            .min()?;
        Some(Duration::from_nanos(u64::try_from(fastest).ok()?))
    }

    pub fn forget(&mut self) {
        self.exchanges.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000_000;
    const DEVICE_AHEAD: u64 = 5_000_000_000;

    fn exchange(clock: &mut ClockSync, sent: u64, there: u64, back: u64, drift_ppm: u64) {
        let arrived = sent + there;
        let device = arrived + DEVICE_AHEAD + arrived * drift_ppm / 1_000_000;
        clock.answered(sent, device, arrived + back);
    }

    fn offset_error_ms(clock: &ClockSync, at: u64, drift_ppm: u64) -> f64 {
        let truth = DEVICE_AHEAD + at * drift_ppm / 1_000_000;
        (clock.offset_ns().unwrap() - i64::try_from(truth).unwrap()) as f64 / MS as f64
    }

    #[test]
    fn nothing_is_known_before_an_answer() {
        assert_eq!(ClockSync::default().offset_ns(), None);
    }

    #[test]
    fn symmetric_trips_give_the_offset() {
        let mut clock = ClockSync::default();
        for index in 0..10 {
            exchange(&mut clock, index * 250 * MS, 2 * MS, 2 * MS, 0);
        }
        assert!(offset_error_ms(&clock, 0, 0).abs() < 0.01);
        assert_eq!(clock.round_trip(), Some(Duration::from_millis(4)));
    }

    #[test]
    fn slow_lopsided_trips_are_left_out() {
        let mut clock = ClockSync::default();
        for index in 0..16 {
            let there = if index % 3 == 0 { 40 * MS } else { 2 * MS };
            exchange(&mut clock, index * 250 * MS, there, 2 * MS, 0);
        }
        assert!(offset_error_ms(&clock, 0, 0).abs() < 0.01);
    }

    #[test]
    fn a_drifting_device_clock_is_followed() {
        let mut clock = ClockSync::default();
        let mut at = 0;
        for index in 0..400 {
            at = index * 250 * MS;
            let jitter = (index % 4) * MS / 2;
            exchange(&mut clock, at, 2 * MS + jitter, 2 * MS, 100);
        }
        assert!(offset_error_ms(&clock, at, 100).abs() < 0.5);
    }

    #[test]
    fn an_answer_from_before_it_was_asked_is_ignored() {
        let mut clock = ClockSync::default();
        clock.answered(10, 5, 9);
        assert_eq!(clock.offset_ns(), None);
    }

    #[test]
    fn the_monotonic_clock_moves_on() {
        let first = monotonic_ns();
        assert!(monotonic_ns() >= first);
    }
}
