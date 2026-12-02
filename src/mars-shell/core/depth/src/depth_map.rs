use mars_picture::{Channels, Picture};

const LOW_PERCENTILE: f64 = 1.0;
const HIGH_PERCENTILE: f64 = 99.0;
const SMALLEST_SPREAD: f32 = 1e-6;
const DILATION_REACH: usize = 1;
const BLUR_SIGMA: f64 = 0.8;
const BLUR_TRUNCATE: f64 = 4.0;

pub(crate) struct DepthMap {
    pub width: usize,
    pub height: usize,
    pub values: Vec<f32>,
}

pub(crate) struct Normalised {
    pub map: DepthMap,
    pub spread: f32,
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a rank inside the sorted values, floored first"
)]
fn percentile(sorted: &[f32], percent: f64) -> f32 {
    let rank = percent / 100.0 * (sorted.len() - 1) as f64;
    let below = rank.floor() as usize;
    let above = (below + 1).min(sorted.len() - 1);
    let weight = (rank - rank.floor()) as f32;
    sorted[below] + (sorted[above] - sorted[below]) * weight
}

fn reflected(index: isize, length: usize) -> usize {
    let length = isize::try_from(length).expect("a map side fits isize");
    let period = 2 * length;
    let folded = index.rem_euclid(period);
    let inside = if folded < length {
        folded
    } else {
        period - 1 - folded
    };
    usize::try_from(inside).expect("a folded index is never negative")
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a normalised weight lies between 0 and 1"
)]
fn gaussian_weights() -> Vec<f32> {
    let radius = (BLUR_TRUNCATE * BLUR_SIGMA + 0.5).floor();
    let mut weights = Vec::new();
    let mut offset = -radius;
    while offset <= radius {
        weights.push((-0.5 * offset * offset / (BLUR_SIGMA * BLUR_SIGMA)).exp());
        offset += 1.0;
    }
    let total: f64 = weights.iter().sum();
    weights
        .iter()
        .map(|weight| (weight / total) as f32)
        .collect()
}

impl DepthMap {
    fn at(&self, x: isize, y: isize) -> f32 {
        self.values[reflected(y, self.height) * self.width + reflected(x, self.width)]
    }

    fn mapped(&self, value_at: impl Fn(isize, isize) -> f32) -> DepthMap {
        let mut values = Vec::with_capacity(self.values.len());
        for y in 0..self.height {
            for x in 0..self.width {
                let x = isize::try_from(x).expect("a map side fits isize");
                let y = isize::try_from(y).expect("a map side fits isize");
                values.push(value_at(x, y));
            }
        }
        DepthMap {
            width: self.width,
            height: self.height,
            values,
        }
    }

    #[must_use]
    pub(crate) fn normalised(&self) -> Normalised {
        let mut sorted = self.values.clone();
        sorted.sort_by(f32::total_cmp);
        let low = percentile(&sorted, LOW_PERCENTILE);
        let high = percentile(&sorted, HIGH_PERCENTILE);
        let spread = high - low;
        let scale = spread.max(SMALLEST_SPREAD);
        let values = self
            .values
            .iter()
            .map(|value| ((value - low) / scale).clamp(0.0, 1.0))
            .collect();
        Normalised {
            map: DepthMap {
                width: self.width,
                height: self.height,
                values,
            },
            spread,
        }
    }

    fn dilated(&self) -> DepthMap {
        let reach = isize::try_from(DILATION_REACH).expect("a small reach fits isize");
        self.mapped(|x, y| {
            let mut nearest = f32::MIN;
            for dy in -reach..=reach {
                for dx in -reach..=reach {
                    nearest = nearest.max(self.at(x + dx, y + dy));
                }
            }
            nearest
        })
    }

    fn blurred(&self) -> DepthMap {
        let weights = gaussian_weights();
        let radius = isize::try_from(weights.len() / 2).expect("a small radius fits isize");
        let along = |map: &DepthMap, step_x: isize, step_y: isize| {
            map.mapped(|x, y| {
                (-radius..=radius)
                    .zip(&weights)
                    .map(|(offset, weight)| {
                        weight * map.at(x + offset * step_x, y + offset * step_y)
                    })
                    .sum()
            })
        };
        let down = along(self, 0, 1);
        along(&down, 1, 0)
    }

    #[must_use]
    pub(crate) fn smoothed(&self) -> DepthMap {
        self.dilated().blurred()
    }

    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a value from 0 to 1, scaled to 255 and rounded"
    )]
    pub(crate) fn to_grey_picture(&self) -> Picture {
        Picture {
            width: self.width,
            height: self.height,
            channels: Channels::Grey,
            samples: self
                .values
                .iter()
                .map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u8)
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(width: usize, height: usize, values: Vec<f32>) -> DepthMap {
        DepthMap {
            width,
            height,
            values,
        }
    }

    #[test]
    fn normalising_stretches_the_middle_to_zero_and_one() {
        let values: Vec<f32> = (0..=100).map(|step| step as f32).collect();
        let normalised = map(101, 1, values).normalised();
        assert!((normalised.spread - 98.0).abs() < 1e-4);
        assert!(normalised.map.values[0].abs() < 1e-6);
        assert!((normalised.map.values[50] - 0.5).abs() < 1e-6);
        assert!((normalised.map.values[100] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn smoothing_spreads_a_near_point_outwards() {
        let mut values = vec![0.0; 49];
        values[24] = 1.0;
        let smoothed = map(7, 7, values).smoothed();
        assert!(smoothed.values[24] > smoothed.values[17]);
        assert!(smoothed.values[17] > smoothed.values[10]);
        assert!(smoothed.values[10] > 0.0);
    }

    #[test]
    fn smoothing_keeps_an_even_map_even() {
        let smoothed = map(5, 4, vec![0.4; 20]).smoothed();
        assert!(
            smoothed
                .values
                .iter()
                .all(|value| (value - 0.4).abs() < 1e-5)
        );
    }

    #[test]
    fn edges_reflect_like_the_trial_filters() {
        assert_eq!(reflected(-1, 5), 0);
        assert_eq!(reflected(-3, 5), 2);
        assert_eq!(reflected(5, 5), 4);
        assert_eq!(reflected(7, 5), 2);
    }
}
