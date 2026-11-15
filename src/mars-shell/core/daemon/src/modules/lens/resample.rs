use std::f64::consts::PI;

use super::picture::whole;

#[derive(Clone, Copy)]
pub(super) enum Filter {
    Bilinear,
    Bicubic,
    Lanczos,
}

impl Filter {
    fn support(self) -> f64 {
        match self {
            Filter::Bilinear => 1.0,
            Filter::Bicubic => 2.0,
            Filter::Lanczos => 3.0,
        }
    }

    fn weight(self, x: f64) -> f64 {
        let x = x.abs();
        match self {
            Filter::Bilinear => (1.0 - x).max(0.0),
            Filter::Bicubic => bicubic(x),
            Filter::Lanczos if x < 3.0 => sinc(x) * sinc(x / 3.0),
            Filter::Lanczos => 0.0,
        }
    }
}

const BICUBIC_A: f64 = -0.5;

fn bicubic(x: f64) -> f64 {
    if x < 1.0 {
        ((BICUBIC_A + 2.0) * x - (BICUBIC_A + 3.0)) * x * x + 1.0
    } else if x < 2.0 {
        (((x - 5.0) * x + 8.0) * x - 4.0) * BICUBIC_A
    } else {
        0.0
    }
}

fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        1.0
    } else {
        (PI * x).sin() / (PI * x)
    }
}

struct Taps {
    first: usize,
    weights: Vec<f64>,
}

fn taps(from: usize, to: usize, filter: Filter) -> Vec<Taps> {
    let scale = from as f64 / to as f64;
    let stretch = scale.max(1.0);
    let support = filter.support() * stretch;
    (0..to)
        .map(|out| {
            let centre = (out as f64 + 0.5) * scale;
            let first = whole(centre - support + 0.5);
            let last = whole(centre + support + 0.5).min(from);
            let mut weights: Vec<f64> = (first..last)
                .map(|source| filter.weight((source as f64 - centre + 0.5) / stretch))
                .collect();
            let total: f64 = weights.iter().sum();
            if total != 0.0 {
                for weight in &mut weights {
                    *weight /= total;
                }
            }
            Taps { first, weights }
        })
        .collect()
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a level clamped to 0..=255 after rounding"
)]
fn to_level(value: f64) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

pub(super) struct Plane<'pixels> {
    pub width: usize,
    pub height: usize,
    pub channels: usize,
    pub pixels: &'pixels [u8],
}

fn across(plane: &Plane, to_width: usize, filter: Filter) -> Vec<u8> {
    let channels = plane.channels;
    let mut out = Vec::with_capacity(to_width * plane.height * channels);
    let all = taps(plane.width, to_width, filter);
    for row in plane.pixels.chunks_exact(plane.width * channels) {
        for tap in &all {
            for channel in 0..channels {
                let sum: f64 = tap
                    .weights
                    .iter()
                    .enumerate()
                    .map(|(i, w)| w * f64::from(row[(tap.first + i) * channels + channel]))
                    .sum();
                out.push(to_level(sum));
            }
        }
    }
    out
}

fn down(plane: &Plane, to_height: usize, filter: Filter) -> Vec<u8> {
    let stride = plane.width * plane.channels;
    let mut out = Vec::with_capacity(stride * to_height);
    for tap in taps(plane.height, to_height, filter) {
        for column in 0..stride {
            let sum: f64 = tap
                .weights
                .iter()
                .enumerate()
                .map(|(i, w)| w * f64::from(plane.pixels[(tap.first + i) * stride + column]))
                .sum();
            out.push(to_level(sum));
        }
    }
    out
}

#[must_use]
pub(super) fn resampled(plane: &Plane, width: usize, height: usize, filter: Filter) -> Vec<u8> {
    let wide = if width == plane.width {
        plane.pixels.to_vec()
    } else {
        across(plane, width, filter)
    };
    if height == plane.height {
        return wide;
    }
    let widened = Plane {
        width,
        height: plane.height,
        channels: plane.channels,
        pixels: &wide,
    };
    down(&widened, height, filter)
}
