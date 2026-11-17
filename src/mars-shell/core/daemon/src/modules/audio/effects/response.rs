use std::f64::consts::PI;

use super::rack::{Band, BandShape, Dynamics, Effect, Stage};

const SAMPLE_RATE: f64 = 48_000.0;
pub(super) const LOWEST: f64 = 20.0;
pub(super) const HIGHEST: f64 = 20_000.0;
const POINTS: usize = 97;
const SHOWN_STEP_DB: f64 = 100.0;

pub(super) const QUIETEST_IN: f64 = -60.0;
const TRANSFER_STEP_DB: f64 = 2.0;
const TRANSFER_POINTS: usize = 31;

fn compressed_db(input: f64, dynamics: &Dynamics) -> f64 {
    let over = input - dynamics.threshold;
    let knee = dynamics.knee / 2.0;
    let slope = 1.0 / dynamics.ratio - 1.0;
    let shaped = if over <= -knee {
        input
    } else if over >= knee {
        input + slope * over
    } else {
        input + slope * (over + knee).powi(2) / (4.0 * knee)
    };
    shaped + dynamics.makeup
}

#[must_use]
pub(super) fn transfers(rack: &[Stage]) -> Vec<Option<Vec<f64>>> {
    let inputs: Vec<f64> = (0..TRANSFER_POINTS)
        .map(|i| QUIETEST_IN + TRANSFER_STEP_DB * i as f64)
        .collect();
    rack.iter()
        .map(|stage| {
            let out: Box<dyn Fn(f64) -> f64> = match &stage.effect {
                Effect::Compressor(dynamics) => Box::new(move |db| compressed_db(db, dynamics)),
                Effect::Limiter { input, ceiling, .. } => {
                    Box::new(move |db| (db + input).min(*ceiling))
                }
                _ => return None,
            };
            Some(
                inputs
                    .iter()
                    .map(|&db| (out(db) * SHOWN_STEP_DB).round() / SHOWN_STEP_DB)
                    .collect(),
            )
        })
        .collect()
}

struct Biquad {
    b: [f64; 3],
    a: [f64; 3],
}

impl Biquad {
    fn of(band: &Band) -> Biquad {
        let gain = 10f64.powf(band.gain / 40.0);
        let omega = 2.0 * PI * band.freq / SAMPLE_RATE;
        let (sin, cos) = omega.sin_cos();
        let alpha = sin / (2.0 * band.q);
        let shelf = 2.0 * gain.sqrt() * alpha;
        let (b, a) = match band.shape {
            BandShape::Bell => (
                [1.0 + alpha * gain, -2.0 * cos, 1.0 - alpha * gain],
                [1.0 + alpha / gain, -2.0 * cos, 1.0 - alpha / gain],
            ),
            BandShape::LowShelf => (
                [
                    gain * ((gain + 1.0) - (gain - 1.0) * cos + shelf),
                    2.0 * gain * ((gain - 1.0) - (gain + 1.0) * cos),
                    gain * ((gain + 1.0) - (gain - 1.0) * cos - shelf),
                ],
                [
                    (gain + 1.0) + (gain - 1.0) * cos + shelf,
                    -2.0 * ((gain - 1.0) + (gain + 1.0) * cos),
                    (gain + 1.0) + (gain - 1.0) * cos - shelf,
                ],
            ),
            BandShape::HighShelf => (
                [
                    gain * ((gain + 1.0) + (gain - 1.0) * cos + shelf),
                    -2.0 * gain * ((gain - 1.0) + (gain + 1.0) * cos),
                    gain * ((gain + 1.0) + (gain - 1.0) * cos - shelf),
                ],
                [
                    (gain + 1.0) - (gain - 1.0) * cos + shelf,
                    2.0 * ((gain - 1.0) - (gain + 1.0) * cos),
                    (gain + 1.0) - (gain - 1.0) * cos - shelf,
                ],
            ),
            BandShape::HighPass => (
                [
                    f64::midpoint(1.0, cos),
                    -(1.0 + cos),
                    f64::midpoint(1.0, cos),
                ],
                [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
            ),
            BandShape::LowPass => (
                [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0],
                [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
            ),
            BandShape::Notch => (
                [1.0, -2.0 * cos, 1.0],
                [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
            ),
        };
        Biquad { b, a }
    }

    fn gain_db(&self, freq: f64) -> f64 {
        let (sin, cos) = (2.0 * PI * freq / SAMPLE_RATE).sin_cos();
        let (cos2, sin2) = (2.0 * cos * cos - 1.0, 2.0 * sin * cos);
        let magnitude = |c: &[f64; 3]| {
            let real = c[0] + c[1] * cos + c[2] * cos2;
            let imaginary = -(c[1] * sin + c[2] * sin2);
            real.hypot(imaginary)
        };
        20.0 * (magnitude(&self.b) / magnitude(&self.a)).log10()
    }
}

fn copies(shape: BandShape) -> f64 {
    match shape {
        BandShape::HighPass | BandShape::LowPass => 2.0,
        _ => 1.0,
    }
}

#[must_use]
pub(super) fn frequencies() -> Vec<f64> {
    let span = (HIGHEST / LOWEST).ln();
    (0..POINTS)
        .map(|i| LOWEST * (span * i as f64 / (POINTS - 1) as f64).exp())
        .collect()
}

struct Equalizers {
    filters: Vec<(Biquad, f64)>,
}

impl Equalizers {
    fn of(rack: &[Stage]) -> Option<Equalizers> {
        let mut filters = Vec::new();
        let mut any = false;
        for stage in rack.iter().filter(|s| s.on) {
            if let Effect::Equalizer { bands, .. } = &stage.effect {
                any = true;
                filters.extend(bands.iter().map(|b| (Biquad::of(b), copies(b.shape))));
            }
        }
        any.then_some(Equalizers { filters })
    }

    fn db_at(&self, freq: f64) -> f64 {
        self.filters.iter().map(|(f, n)| n * f.gain_db(freq)).sum()
    }
}

#[must_use]
pub(super) fn handles(rack: &[Stage]) -> Vec<Option<Vec<[f64; 2]>>> {
    let Some(equalizers) = Equalizers::of(rack) else {
        return vec![None; rack.len()];
    };
    rack.iter()
        .map(|stage| match &stage.effect {
            Effect::Equalizer { bands, .. } if stage.on => Some(
                bands
                    .iter()
                    .map(|band| {
                        let db =
                            (equalizers.db_at(band.freq) * SHOWN_STEP_DB).round() / SHOWN_STEP_DB;
                        [band.freq, db]
                    })
                    .collect(),
            ),
            _ => None,
        })
        .collect()
}

#[must_use]
pub(super) fn equalizer_curve(rack: &[Stage]) -> Option<Vec<f64>> {
    let equalizers = Equalizers::of(rack)?;
    let curve = frequencies()
        .into_iter()
        .map(|freq| (equalizers.db_at(freq) * SHOWN_STEP_DB).round() / SHOWN_STEP_DB)
        .collect();
    Some(curve)
}

#[cfg(test)]
mod tests {
    use super::super::rack::Preset;
    use super::*;

    #[test]
    fn warm_draws_what_the_chain_measured() {
        let mut rack = Preset::Warm.rack();
        for (index, stage) in rack.iter_mut().enumerate() {
            stage.on = index == 2;
        }
        let equalizers = Equalizers::of(&rack).unwrap();
        let measured = [
            (60.0, -17.79),
            (230.0, 7.63),
            (860.0, -4.58),
            (4000.0, 2.40),
            (16_000.0, 8.19),
        ];
        for (freq, db) in measured {
            let drawn = equalizers.db_at(freq);
            assert!(
                (drawn - db).abs() < 0.02,
                "{freq} Hz: drawn {drawn}, measured {db}"
            );
        }
        assert_eq!(equalizer_curve(&rack).unwrap().len(), POINTS);
    }

    #[test]
    fn the_compressor_curve_bends_at_the_threshold() {
        let rack = Preset::Warm.rack();
        let curves = transfers(&rack);
        let compressor = curves[3].as_ref().unwrap();
        assert!((compressor[0] - -54.0).abs() < 1e-9);
        assert!((compressor[TRANSFER_POINTS - 1] - -9.0).abs() < 1e-9);
        assert!(curves[0].is_none());
        let limiter = curves[5].as_ref().unwrap();
        assert!((limiter.last().unwrap() - -1.0).abs() < 1e-9);
    }

    #[test]
    fn no_equalizer_draws_nothing() {
        assert!(equalizer_curve(&Preset::Flat.rack()).is_none());
    }
}
