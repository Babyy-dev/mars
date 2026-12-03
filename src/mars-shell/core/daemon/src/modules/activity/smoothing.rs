const TIME_CONSTANT_SECONDS: f64 = 4.0;
const SHOWN_AS_ZERO_BELOW: f64 = 0.0005;

#[derive(Debug, Default)]
pub(super) struct Smoothed {
    mean: Option<f64>,
}

impl Smoothed {
    pub(super) fn add(&mut self, value: f64, seconds: f64) -> f64 {
        let weight = 1.0 - (-seconds.max(0.0) / TIME_CONSTANT_SECONDS).exp();
        let mean = self
            .mean
            .map_or(value, |mean| mean + weight * (value - mean));
        self.mean = Some(mean);
        self.shown()
    }

    #[must_use]
    pub(super) fn shown(&self) -> f64 {
        self.mean
            .filter(|mean| *mean >= SHOWN_AS_ZERO_BELOW)
            .unwrap_or(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_value_shows_as_is_and_later_ones_move_it_part_way() {
        let mut smoothed = Smoothed::default();
        assert!((smoothed.add(0.4, 1.0) - 0.4).abs() < 1e-9);
        let next = smoothed.add(0.0, 1.0);
        assert!(next > 0.3 && next < 0.4, "{next}");
    }

    #[test]
    fn a_spike_of_one_second_moves_the_mean_by_a_fifth_of_it() {
        let mut smoothed = Smoothed::default();
        smoothed.add(0.1, 1.0);
        let spiked = smoothed.add(1.1, 1.0);
        assert!((spiked - 0.1 - (1.0 - (-0.25f64).exp())).abs() < 1e-9);
    }

    #[test]
    fn nothing_shows_before_the_first_value() {
        let mut smoothed = Smoothed::default();
        assert!(smoothed.shown().abs() < 1e-12);
        smoothed.add(0.4, 1.0);
        assert!((smoothed.shown() - 0.4).abs() < 1e-9);
    }

    #[test]
    fn a_row_gone_quiet_reaches_zero() {
        let mut smoothed = Smoothed::default();
        smoothed.add(0.05, 1.0);
        let shown = (0..30).fold(1.0, |_, _| smoothed.add(0.0, 1.0));
        assert!(shown.abs() < 1e-12);
    }
}
