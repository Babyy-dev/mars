use super::median_cut::{PaletteColour, quantized};
use super::resample::resized;
use super::rgb_image::RgbImage;
use crate::util::colour::{self, Hls, hls_of, rgb_of};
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in super::super) struct Accent {
    pub dark: Option<String>,
    pub light: Option<String>,
    pub mean: Option<String>,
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
    colour::hex(rgb.map(|c| u8::try_from(py::round(c * 255.0).clamp(0, 255)).unwrap_or(u8::MAX)))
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
