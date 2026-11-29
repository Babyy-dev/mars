use std::f64::consts::PI;

use crate::picture::Picture;

const X_COMPONENTS: usize = 4;
const Y_COMPONENTS: usize = 3;
const BASE83: &[u8; 83] =
    b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz#$%*+,-.:;=?@[]^_{|}~";
const AC_STEPS: f64 = 166.0;
const MOST_QUANTISED_MAX: f64 = 82.0;
const AC_LEVELS: usize = 19;
const MOST_AC_LEVEL: f64 = 18.0;

#[must_use]
pub(crate) fn blurhash(picture: &Picture) -> String {
    let linear: Vec<[f64; 3]> = picture
        .rgba
        .chunks_exact(4)
        .map(|pixel| {
            [
                srgb_to_linear(pixel[0]),
                srgb_to_linear(pixel[1]),
                srgb_to_linear(pixel[2]),
            ]
        })
        .collect();
    let mut factors = Vec::with_capacity(X_COMPONENTS * Y_COMPONENTS);
    for j in 0..Y_COMPONENTS {
        for i in 0..X_COMPONENTS {
            factors.push(factor(&linear, picture.width, picture.height, i, j));
        }
    }
    let (dc, ac) = factors
        .split_first()
        .expect("a 4 by 3 hash always has a DC component");
    let mut hash = String::new();
    encode83(&mut hash, (X_COMPONENTS - 1) + (Y_COMPONENTS - 1) * 9, 1);
    let actual_max = ac
        .iter()
        .flatten()
        .fold(0.0_f64, |most, value| most.max(value.abs()));
    let quantised_max = rounded_down(
        (actual_max * AC_STEPS - 0.5)
            .floor()
            .clamp(0.0, MOST_QUANTISED_MAX),
    );
    let maximum = (quantised_max as f64 + 1.0) / AC_STEPS;
    encode83(&mut hash, quantised_max, 1);
    encode83(&mut hash, encode_dc(*dc), 4);
    for component in ac {
        encode83(&mut hash, encode_ac(*component, maximum), 2);
    }
    hash
}

fn factor(linear: &[[f64; 3]], width: usize, height: usize, i: usize, j: usize) -> [f64; 3] {
    let mut sum = [0.0; 3];
    for y in 0..height {
        let basis_y = (PI * j as f64 * y as f64 / height as f64).cos();
        for x in 0..width {
            let basis = basis_y * (PI * i as f64 * x as f64 / width as f64).cos();
            for (total, value) in sum.iter_mut().zip(linear[y * width + x]) {
                *total += basis * value;
            }
        }
    }
    let normalisation = if i == 0 && j == 0 { 1.0 } else { 2.0 };
    let scale = normalisation / (width * height).max(1) as f64;
    sum.map(|total| total * scale)
}

fn srgb_to_linear(value: u8) -> f64 {
    let value = f64::from(value) / 255.0;
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(value: f64) -> usize {
    let value = value.clamp(0.0, 1.0);
    let srgb = if value <= 0.003_130_8 {
        value * 12.92 * 255.0 + 0.5
    } else {
        (1.055 * value.powf(1.0 / 2.4) - 0.055) * 255.0 + 0.5
    };
    rounded_down(srgb.trunc())
}

fn encode_dc([red, green, blue]: [f64; 3]) -> usize {
    (linear_to_srgb(red) << 16) + (linear_to_srgb(green) << 8) + linear_to_srgb(blue)
}

fn encode_ac([red, green, blue]: [f64; 3], maximum: f64) -> usize {
    let level = |value: f64| {
        let scaled = (value / maximum).abs().sqrt().copysign(value);
        rounded_down((scaled * 9.0 + 9.5).floor().clamp(0.0, MOST_AC_LEVEL))
    };
    level(red) * AC_LEVELS * AC_LEVELS + level(green) * AC_LEVELS + level(blue)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "every caller floors or truncates a value it clamped to 0..=16777215 first"
)]
fn rounded_down(value: f64) -> usize {
    value.max(0.0) as usize
}

fn encode83(out: &mut String, value: usize, length: u32) {
    for place in (0..length).rev() {
        let digit = value / BASE83.len().pow(place) % BASE83.len();
        out.push(char::from(BASE83[digit]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(pixel: [u8; 4]) -> Picture {
        Picture {
            width: 8,
            height: 6,
            rgba: pixel.repeat(8 * 6),
        }
    }

    fn decode83(text: &str) -> usize {
        text.bytes().fold(0, |value, letter| {
            value * 83 + BASE83.iter().position(|&digit| digit == letter).unwrap()
        })
    }

    #[test]
    fn black_matches_the_reference_hash() {
        assert_eq!(
            blurhash(&solid([0, 0, 0, 255])),
            "L00000fQfQfQfQfQfQfQfQfQfQfQ"
        );
    }

    #[test]
    fn the_dc_term_keeps_the_average_colour() {
        let hash = blurhash(&solid([128, 128, 128, 255]));
        assert_eq!(hash.len(), 28);
        assert_eq!(&hash[..1], "L");
        assert_eq!(decode83(&hash[2..6]), 0x80_80_80);
    }

    #[test]
    fn a_split_picture_has_a_horizontal_component() {
        let mut picture = solid([0, 0, 0, 255]);
        for row in picture.rgba.chunks_exact_mut(8 * 4) {
            row[4 * 4..].fill(255);
        }
        let hash = blurhash(&picture);
        assert_ne!(&hash[6..8], "fQ");
        assert_ne!(&hash[1..2], "0");
    }
}
