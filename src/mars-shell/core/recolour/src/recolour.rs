use std::num::NonZero;
use std::thread;

use crate::picture::Picture;

const SIGMA: f32 = 42.0 / 255.0;
const NEAREST_BOOST: f32 = 0.6;
const LUMA_KEPT: f32 = 0.55;
const RED_WEIGHT: f32 = 0.299;
const GREEN_WEIGHT: f32 = 0.587;
const BLUE_WEIGHT: f32 = 0.114;
const DISTANCE_SCALE: f32 = 3.0;
const CHANNEL_MAX: f32 = 255.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Colour {
    pub red: f32,
    pub green: f32,
    pub blue: f32,
}

impl Colour {
    #[must_use]
    pub(crate) fn from_hex(text: &str) -> Option<Colour> {
        let hex = text.strip_prefix('#').unwrap_or(text);
        if hex.len() != 6 || !hex.is_ascii() {
            return None;
        }
        let channel = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
        Some(Colour::from_bytes([channel(0)?, channel(2)?, channel(4)?]))
    }

    #[must_use]
    pub(crate) fn from_bytes(bytes: [u8; 3]) -> Colour {
        let unit = |byte: u8| f32::from(byte) / CHANNEL_MAX;
        Colour {
            red: unit(bytes[0]),
            green: unit(bytes[1]),
            blue: unit(bytes[2]),
        }
    }

    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "each channel is clamped to 0..=1 and rounded first, so it lands in 0..=255"
    )]
    pub(crate) fn to_bytes(self) -> [u8; 3] {
        let byte = |unit: f32| (unit.clamp(0.0, 1.0) * CHANNEL_MAX).round() as u8;
        [byte(self.red), byte(self.green), byte(self.blue)]
    }

    #[must_use]
    pub(crate) fn luma(self) -> f32 {
        RED_WEIGHT * self.red + GREEN_WEIGHT * self.green + BLUE_WEIGHT * self.blue
    }

    fn distance_squared(self, other: Colour) -> f32 {
        let red = self.red - other.red;
        let green = self.green - other.green;
        let blue = self.blue - other.blue;
        DISTANCE_SCALE
            * (RED_WEIGHT * red * red + GREEN_WEIGHT * green * green + BLUE_WEIGHT * blue * blue)
    }

    fn plus(self, amount: f32) -> Colour {
        Colour {
            red: self.red + amount,
            green: self.green + amount,
            blue: self.blue + amount,
        }
    }

    fn mixed_with(self, other: Colour, amount: f32) -> Colour {
        let mix = |from: f32, to: f32| (from + (to - from) * amount).clamp(0.0, 1.0);
        Colour {
            red: mix(self.red, other.red),
            green: mix(self.green, other.green),
            blue: mix(self.blue, other.blue),
        }
    }
}

pub(crate) struct Palette(Vec<Colour>);

impl Palette {
    #[must_use]
    pub(crate) fn new(colours: Vec<Colour>) -> Option<Palette> {
        (!colours.is_empty()).then_some(Palette(colours))
    }

    fn mapped(&self, colour: Colour) -> Colour {
        let two_sigma_squared = 2.0 * SIGMA * SIGMA;
        let mut nearest = 0;
        let mut nearest_distance = f32::INFINITY;
        let mut weight_sum = 0.0;
        let mut red = 0.0;
        let mut green = 0.0;
        let mut blue = 0.0;
        for (index, entry) in self.0.iter().enumerate() {
            let distance = colour.distance_squared(*entry);
            if distance < nearest_distance {
                nearest = index;
                nearest_distance = distance;
            }
            let weight = (-distance / two_sigma_squared).exp();
            weight_sum += weight;
            red += weight * entry.red;
            green += weight * entry.green;
            blue += weight * entry.blue;
        }
        let nearest_colour = self.0[nearest];
        if weight_sum <= 0.0 {
            return nearest_colour;
        }
        let boost = NEAREST_BOOST * weight_sum;
        let total = weight_sum + boost;
        Colour {
            red: (red + boost * nearest_colour.red) / total,
            green: (green + boost * nearest_colour.green) / total,
            blue: (blue + boost * nearest_colour.blue) / total,
        }
    }

    #[must_use]
    pub(crate) fn recoloured(&self, colour: Colour, strength: f32) -> Colour {
        let mapped = self.mapped(colour);
        let luma_kept = mapped.plus(LUMA_KEPT * (colour.luma() - mapped.luma()));
        colour.mixed_with(luma_kept, strength)
    }
}

fn recolour_rows(samples: &mut [u8], channels: usize, palette: &Palette, strength: f32) {
    for pixel in samples.chunks_exact_mut(channels) {
        let colour = Colour::from_bytes([pixel[0], pixel[1], pixel[2]]);
        pixel[..3].copy_from_slice(&palette.recoloured(colour, strength).to_bytes());
    }
}

pub(crate) fn recolour_in_place(picture: &mut Picture, palette: &Palette, strength: f32) {
    let threads = thread::available_parallelism().map_or(1, NonZero::get);
    let row_bytes = picture.width * picture.channels;
    let rows_per_thread = picture.height.div_ceil(threads).max(1);
    let channels = picture.channels;
    thread::scope(|scope| {
        for band in picture.samples.chunks_mut(rows_per_thread * row_bytes) {
            scope.spawn(move || recolour_rows(band, channels, palette, strength));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const STRENGTH: f32 = 0.85;
    const NEAR: f32 = 0.002;

    fn hex(text: &str) -> Colour {
        Colour::from_hex(text).unwrap()
    }

    fn spread() -> Palette {
        Palette::new(
            ["#000000", "#ffffff", "#ff0000", "#00ff00", "#0000ff"]
                .map(hex)
                .to_vec(),
        )
        .unwrap()
    }

    fn close(left: Colour, right: Colour) -> bool {
        (left.red - right.red).abs() < NEAR
            && (left.green - right.green).abs() < NEAR
            && (left.blue - right.blue).abs() < NEAR
    }

    #[test]
    fn a_palette_colour_maps_to_itself() {
        let palette = spread();
        for colour in ["#000000", "#ffffff", "#ff0000", "#00ff00", "#0000ff"].map(hex) {
            let out = palette.recoloured(colour, STRENGTH);
            assert!(close(out, colour), "{colour:?} became {out:?}");
        }
    }

    #[test]
    fn luma_moves_only_the_kept_share_towards_the_palette() {
        let only = hex("#88c0d0");
        let palette = Palette::new(vec![only]).unwrap();
        for grey in ["#202020", "#808080", "#d0d0d0"].map(hex) {
            let out = palette.recoloured(grey, STRENGTH);
            let expected = grey.luma() + STRENGTH * (1.0 - LUMA_KEPT) * (only.luma() - grey.luma());
            assert!(
                (out.luma() - expected).abs() < NEAR,
                "{grey:?}: {} vs {expected}",
                out.luma()
            );
        }
    }

    #[test]
    fn a_colour_between_two_entries_leans_to_the_nearer_one() {
        let palette = Palette::new(vec![hex("#2e3440"), hex("#88c0d0")]).unwrap();
        let out = palette.recoloured(hex("#3a4250"), 1.0);
        let towards_dark = out.distance_squared(hex("#2e3440"));
        let towards_light = out.distance_squared(hex("#88c0d0"));
        assert!(towards_dark < towards_light, "{out:?}");
    }

    #[test]
    fn strength_zero_leaves_the_picture_alone() {
        let palette = spread();
        let colour = hex("#7a3f91");
        assert_eq!(
            palette.recoloured(colour, 0.0).to_bytes(),
            colour.to_bytes()
        );
    }
}
