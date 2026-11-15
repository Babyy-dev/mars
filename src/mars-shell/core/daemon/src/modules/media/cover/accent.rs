use super::median_cut::{PaletteColour, quantized};
use super::resample::resized;
use super::rgb_image::RgbImage;
use crate::util::py;

const THUMBNAIL_SIDE: usize = 48;
const PALETTE_SIZE: usize = 8;
const GREY_BELOW_SATURATION: f64 = 0.18;
const DIM_BELOW_LIGHTNESS: f64 = 0.12;
const GLARE_ABOVE_LIGHTNESS: f64 = 0.92;
const DIM_OR_GLARE_WEIGHT: f64 = 0.25;
const SATURATION_BASE: f64 = 0.1;
const DARK_THEME_MIN_LIGHTNESS: f64 = 0.68;
const LIGHT_THEME_MAX_LIGHTNESS: f64 = 0.40;
const MIN_SATURATION: f64 = 0.35;
const MAX_SATURATION: f64 = 0.75;
const ONE_THIRD: f64 = 1.0 / 3.0;
const ONE_SIXTH: f64 = 1.0 / 6.0;
const TWO_THIRDS: f64 = 2.0 / 3.0;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in super::super) struct Accent {
    pub dark: Option<String>,
    pub light: Option<String>,
    pub mean: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Hls {
    hue: f64,
    lightness: f64,
    saturation: f64,
}

#[expect(
    clippy::float_cmp,
    reason = "max and min are one of the channels themselves, compared as colorsys does"
)]
fn hls_of(rgb: [f64; 3]) -> Hls {
    let [r, g, b] = rgb;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let sum = max + min;
    let range = max - min;
    let lightness = sum / 2.0;
    if min == max {
        return Hls {
            hue: 0.0,
            lightness,
            saturation: 0.0,
        };
    }
    let saturation = if lightness <= 0.5 {
        range / sum
    } else {
        range / (2.0 - max - min)
    };
    let (rc, gc, bc) = ((max - r) / range, (max - g) / range, (max - b) / range);
    let hue = if r == max {
        bc - gc
    } else if g == max {
        2.0 + rc - bc
    } else {
        4.0 + gc - rc
    };
    Hls {
        hue: (hue / 6.0).rem_euclid(1.0),
        lightness,
        saturation,
    }
}

fn channel(m1: f64, m2: f64, hue: f64) -> f64 {
    let hue = hue.rem_euclid(1.0);
    if hue < ONE_SIXTH {
        m1 + (m2 - m1) * hue * 6.0
    } else if hue < 0.5 {
        m2
    } else if hue < TWO_THIRDS {
        m1 + (m2 - m1) * (TWO_THIRDS - hue) * 6.0
    } else {
        m1
    }
}

fn rgb_of(hls: Hls) -> [f64; 3] {
    let Hls {
        hue,
        lightness: l,
        saturation: s,
    } = hls;
    if s == 0.0 {
        return [l; 3];
    }
    let m2 = if l <= 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let m1 = 2.0 * l - m2;
    [
        channel(m1, m2, hue + ONE_THIRD),
        channel(m1, m2, hue),
        channel(m1, m2, hue - ONE_THIRD),
    ]
}

fn score(colour: &PaletteColour, hls: Hls) -> f64 {
    let dim_or_glare = hls.lightness < DIM_BELOW_LIGHTNESS || hls.lightness > GLARE_ABOVE_LIGHTNESS;
    let weight = if dim_or_glare {
        DIM_OR_GLARE_WEIGHT
    } else {
        1.0
    };
    f64::from(colour.count) * (SATURATION_BASE + hls.saturation) * weight
}

fn most_characteristic(palette: &[PaletteColour]) -> Option<Hls> {
    let mut best = None;
    let mut best_score = 0.0;
    for colour in palette {
        let hls = hls_of(colour.colour.map(|c| f64::from(c) / 255.0));
        let score = score(colour, hls);
        if hls.saturation >= GREY_BELOW_SATURATION && score > best_score {
            best = Some(hls);
            best_score = score;
        }
    }
    best
}

fn hex_of(rgb: [f64; 3]) -> String {
    let [r, g, b] = rgb.map(|c| py::round(c * 255.0));
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn readable(colour: Hls, lightness: f64) -> String {
    hex_of(rgb_of(Hls {
        hue: colour.hue,
        lightness,
        saturation: colour.saturation.clamp(MIN_SATURATION, MAX_SATURATION),
    }))
}

#[must_use]
pub(super) fn palette_of(image: &RgbImage) -> Vec<PaletteColour> {
    let thumbnail = resized(image, THUMBNAIL_SIDE, THUMBNAIL_SIDE);
    quantized(&thumbnail.pixels, PALETTE_SIZE)
}

fn mean_of(image: &RgbImage) -> [f64; 3] {
    let count = image.pixels.len().max(1) as f64;
    let mut sums = [0.0_f64; 3];
    for pixel in &image.pixels {
        for (sum, channel) in sums.iter_mut().zip(pixel) {
            *sum += f64::from(*channel);
        }
    }
    sums.map(|sum| sum / count / 255.0)
}

#[must_use]
pub(super) fn accent_of(image: &RgbImage) -> Accent {
    let mean = Some(hex_of(mean_of(&resized(
        image,
        THUMBNAIL_SIDE,
        THUMBNAIL_SIDE,
    ))));
    let Some(colour) = most_characteristic(&palette_of(image)) else {
        return Accent {
            mean,
            ..Accent::default()
        };
    };
    Accent {
        dark: Some(readable(
            colour,
            colour.lightness.max(DARK_THEME_MIN_LIGHTNESS),
        )),
        light: Some(readable(
            colour,
            colour.lightness.min(LIGHT_THEME_MAX_LIGHTNESS),
        )),
        mean,
    }
}
