use super::rgb_image::{Rgb, RgbImage};

const PRECISION_BITS: u32 = 32 - 8 - 2;
const BICUBIC_SUPPORT: f64 = 2.0;
const BICUBIC_A: f64 = -0.5;

fn bicubic(x: f64) -> f64 {
    let x = x.abs();
    if x < 1.0 {
        ((BICUBIC_A + 2.0) * x - (BICUBIC_A + 3.0)) * x * x + 1.0
    } else if x < 2.0 {
        (((x - 5.0) * x + 8.0) * x - 4.0) * BICUBIC_A
    } else {
        0.0
    }
}

struct Taps {
    first: usize,
    weights: Vec<i32>,
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "C's (int) of a small value: truncated toward zero, as Pillow does"
)]
fn truncated(x: f64) -> i64 {
    x.trunc() as i64
}

fn fixed_point(weight: f64) -> i32 {
    let scaled = weight * f64::from(1_u32 << PRECISION_BITS);
    let rounded = if weight < 0.0 {
        scaled - 0.5
    } else {
        scaled + 0.5
    };
    i32::try_from(truncated(rounded)).expect("a normalised weight fits 22 bits")
}

fn taps_for(input: usize, output: usize) -> Vec<Taps> {
    let scale = input as f64 / output as f64;
    let filter_scale = scale.max(1.0);
    let support = BICUBIC_SUPPORT * filter_scale;
    let inverse_filter_scale = 1.0 / filter_scale;
    let input_end = side(input);
    (0..output)
        .map(|out| {
            let center = (out as f64 + 0.5) * scale;
            let first = truncated(center - support + 0.5).max(0);
            let end = truncated(center + support + 0.5).min(input_end);
            let raw: Vec<f64> = (first..end)
                .map(|x| bicubic((x as f64 - center + 0.5) * inverse_filter_scale))
                .collect();
            let total: f64 = raw.iter().sum();
            let normalised = raw
                .iter()
                .map(|w| if total == 0.0 { *w } else { w / total });
            Taps {
                first: usize::try_from(first).expect("clamped to 0 above"),
                weights: normalised.map(fixed_point).collect(),
            }
        })
        .collect()
}

fn clip8(sum: i32) -> u8 {
    u8::try_from((sum >> PRECISION_BITS).clamp(0, 255)).expect("clamped to a byte")
}

fn convolved(taps: &Taps, sample: impl Fn(usize) -> Rgb) -> Rgb {
    let mut sums = [1_i32 << (PRECISION_BITS - 1); 3];
    for (offset, weight) in taps.weights.iter().enumerate() {
        let pixel = sample(taps.first + offset);
        for (sum, channel) in sums.iter_mut().zip(pixel) {
            *sum += i32::from(channel) * weight;
        }
    }
    sums.map(clip8)
}

fn horizontal(image: &RgbImage, width: usize) -> RgbImage {
    let taps = taps_for(image.width, width);
    let mut pixels = Vec::with_capacity(width * image.height);
    for y in 0..image.height {
        for tap in &taps {
            pixels.push(convolved(tap, |x| image.at(x, y)));
        }
    }
    RgbImage {
        width,
        height: image.height,
        pixels,
    }
}

fn vertical(image: &RgbImage, height: usize) -> RgbImage {
    let taps = taps_for(image.height, height);
    let mut pixels = Vec::with_capacity(image.width * height);
    for tap in &taps {
        for x in 0..image.width {
            pixels.push(convolved(tap, |y| image.at(x, y)));
        }
    }
    RgbImage {
        width: image.width,
        height,
        pixels,
    }
}

fn side(pixels: usize) -> i64 {
    i64::try_from(pixels).expect("an image side fits i64")
}

fn horizontal_first(image: &RgbImage, width: usize, height: usize) -> bool {
    let shrunk_rows = side(image.height) - side(height);
    let shrunk_columns = side(image.width) - side(width);
    !(shrunk_rows > 0 && shrunk_rows > shrunk_columns * 2)
}

#[must_use]
pub(super) fn resized(image: &RgbImage, width: usize, height: usize) -> RgbImage {
    let horizontally = |image: &RgbImage| {
        if image.width == width {
            image.clone()
        } else {
            horizontal(image, width)
        }
    };
    let vertically = |image: &RgbImage| {
        if image.height == height {
            image.clone()
        } else {
            vertical(image, height)
        }
    };
    if horizontal_first(image, width, height) {
        vertically(&horizontally(image))
    } else {
        horizontally(&vertically(image))
    }
}
