use std::f32::consts::TAU;

use mars_store_catalog::Brand;

use crate::picture::Picture;
use crate::picture::byte_of;

const RGBA: usize = 4;
const SOLID_ALPHA: u8 = 128;
const GREY_CHROMA: f32 = 0.05;
const HUE_BINS: usize = 12;
const LEAST_COLOURED_SHARE: f32 = 0.04;
const GAMUT_STEPS: usize = 16;
const LIGHT_BAND: Tone = Tone {
    lightness: 0.9,
    most_chroma: 0.06,
};
const DARK_BAND: Tone = Tone {
    lightness: 0.42,
    most_chroma: 0.1,
};

const LINEAR_TO_CONE: [[f32; 3]; 3] = [
    [0.412_221_46, 0.536_332_55, 0.051_445_995],
    [0.211_903_5, 0.680_699_5, 0.107_396_96],
    [0.088_302_46, 0.281_718_85, 0.629_978_7],
];
const CONE_TO_LAB: [[f32; 3]; 3] = [
    [0.210_454_26, 0.793_617_8, -0.004_072_047],
    [1.977_998_5, -2.428_592_2, 0.450_593_7],
    [0.025_904_037, 0.782_771_77, -0.808_675_77],
];
const LAB_TO_CONE: [[f32; 3]; 3] = [
    [1.0, 0.396_337_78, 0.215_803_76],
    [1.0, -0.105_561_346, -0.063_854_17],
    [1.0, -0.089_484_18, -1.291_485_5],
];
const CONE_TO_LINEAR: [[f32; 3]; 3] = [
    [4.076_741_7, -3.307_711_6, 0.230_969_94],
    [-1.268_438, 2.609_757_4, -0.341_319_38],
    [-0.004_196_086_3, -0.703_418_6, 1.707_614_7],
];

struct Tone {
    lightness: f32,
    most_chroma: f32,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Lab {
    lightness: f32,
    a: f32,
    b: f32,
}

impl Lab {
    fn chroma(self) -> f32 {
        self.a.hypot(self.b)
    }

    fn hue(self) -> f32 {
        self.b.atan2(self.a)
    }
}

#[derive(Clone, Copy, Default)]
struct HueBin {
    weight: f32,
    a: f32,
    b: f32,
    pixels: usize,
}

impl HueBin {
    fn joined(self, other: HueBin) -> HueBin {
        HueBin {
            weight: self.weight + other.weight,
            a: self.a + other.a,
            b: self.b + other.b,
            pixels: self.pixels + other.pixels,
        }
    }
}

#[must_use]
pub(crate) fn logo_brand(logo: &Picture) -> Option<Brand> {
    let key = key_colour(logo)?;
    Some(Brand {
        light: toned(key, &LIGHT_BAND),
        dark: toned(key, &DARK_BAND),
    })
}

fn key_colour(logo: &Picture) -> Option<Lab> {
    let mut bins = [HueBin::default(); HUE_BINS];
    let mut solid_pixels = 0_usize;
    for pixel in logo.rgba.chunks_exact(RGBA) {
        if pixel[3] < SOLID_ALPHA {
            continue;
        }
        solid_pixels += 1;
        let lab = lab_of([pixel[0], pixel[1], pixel[2]]);
        let chroma = lab.chroma();
        if chroma < GREY_CHROMA {
            continue;
        }
        let bin = &mut bins[hue_bin(lab.hue())];
        bin.weight += chroma;
        bin.a += lab.a * chroma;
        bin.b += lab.b * chroma;
        bin.pixels += 1;
    }
    let strongest = (0..HUE_BINS)
        .map(|centre| {
            let before = bins[(centre + HUE_BINS - 1) % HUE_BINS];
            let after = bins[(centre + 1) % HUE_BINS];
            bins[centre].joined(before).joined(after)
        })
        .max_by(|one, other| one.weight.total_cmp(&other.weight))?;
    let share = strongest.pixels as f32 / solid_pixels.max(1) as f32;
    if share < LEAST_COLOURED_SHARE {
        return None;
    }
    Some(Lab {
        lightness: 0.0,
        a: strongest.a / strongest.weight,
        b: strongest.b / strongest.weight,
    })
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "floored from a value clamped to 0..HUE_BINS first"
)]
fn hue_bin(hue: f32) -> usize {
    let turns = (hue / TAU).rem_euclid(1.0);
    ((turns * HUE_BINS as f32).floor() as usize).min(HUE_BINS - 1)
}

fn toned(key: Lab, tone: &Tone) -> [u8; 3] {
    let hue = key.hue();
    let wanted = key.chroma().min(tone.most_chroma);
    let at_chroma = |chroma: f32| Lab {
        lightness: tone.lightness,
        a: chroma * hue.cos(),
        b: chroma * hue.sin(),
    };
    let mut inside = 0.0;
    let mut outside = wanted;
    if in_gamut(at_chroma(wanted)) {
        inside = wanted;
    } else {
        for _ in 0..GAMUT_STEPS {
            let middle = f32::midpoint(inside, outside);
            if in_gamut(at_chroma(middle)) {
                inside = middle;
            } else {
                outside = middle;
            }
        }
    }
    linear_of(at_chroma(inside)).map(|channel| byte_of(encoded(channel)))
}

fn in_gamut(lab: Lab) -> bool {
    linear_of(lab)
        .iter()
        .all(|channel| (0.0..=1.0).contains(channel))
}

fn lab_of(rgb: [u8; 3]) -> Lab {
    let linear = rgb.map(|channel| decoded(f32::from(channel) / f32::from(u8::MAX)));
    let cone = times(LINEAR_TO_CONE, linear).map(f32::cbrt);
    let [lightness, a, b] = times(CONE_TO_LAB, cone);
    Lab { lightness, a, b }
}

fn linear_of(lab: Lab) -> [f32; 3] {
    let cone = times(LAB_TO_CONE, [lab.lightness, lab.a, lab.b]).map(|root| root.powi(3));
    times(CONE_TO_LINEAR, cone)
}

fn times(matrix: [[f32; 3]; 3], vector: [f32; 3]) -> [f32; 3] {
    matrix.map(|row| row[0] * vector[0] + row[1] * vector[1] + row[2] * vector[2])
}

fn decoded(encoded: f32) -> f32 {
    if encoded <= 0.040_45 {
        encoded / 12.92
    } else {
        ((encoded + 0.055) / 1.055).powf(2.4)
    }
}

fn encoded(linear: f32) -> f32 {
    if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn logo(pixels: &[([u8; 4], usize)]) -> Picture {
        let rgba: Vec<u8> = pixels
            .iter()
            .flat_map(|&(pixel, count)| std::iter::repeat_n(pixel, count).flatten())
            .collect();
        Picture {
            width: rgba.len() / RGBA,
            height: 1,
            rgba,
        }
    }

    fn hue_of(rgb: [u8; 3]) -> f32 {
        lab_of(rgb).hue()
    }

    #[test]
    fn a_grey_logo_has_no_colour() {
        let grey = logo(&[([40, 40, 40, 255], 50), ([230, 230, 230, 255], 50)]);
        assert_eq!(logo_brand(&grey), None);
    }

    #[test]
    fn a_speck_of_colour_is_not_enough() {
        let mostly_grey = logo(&[([60, 60, 60, 255], 97), ([220, 30, 30, 255], 3)]);
        assert_eq!(logo_brand(&mostly_grey), None);
    }

    #[test]
    fn see_through_pixels_are_ignored() {
        let behind_glass = logo(&[([30, 90, 220, 255], 20), ([230, 40, 40, 10], 200)]);
        let brand = logo_brand(&behind_glass).unwrap();
        assert!((hue_of(brand.dark) - hue_of([30, 90, 220])).abs() < 0.1);
    }

    #[test]
    fn the_biggest_colour_wins_and_keeps_its_hue() {
        let mostly_orange = logo(&[([245, 160, 40, 255], 60), ([40, 110, 230, 255], 30)]);
        let brand = logo_brand(&mostly_orange).unwrap();
        for band in [brand.light, brand.dark] {
            assert!((hue_of(band) - hue_of([245, 160, 40])).abs() < 0.1);
        }
    }

    #[test]
    fn the_light_band_is_light_and_the_dark_band_dark() {
        let blue = logo(&[([30, 90, 220, 255], 10)]);
        let brand = logo_brand(&blue).unwrap();
        assert!((lab_of(brand.light).lightness - LIGHT_BAND.lightness).abs() < 0.01);
        assert!((lab_of(brand.dark).lightness - DARK_BAND.lightness).abs() < 0.01);
    }

    #[test]
    fn colours_survive_the_round_trip() {
        for rgb in [[0, 0, 0], [255, 255, 255], [30, 90, 220], [245, 160, 40]] {
            let back = linear_of(lab_of(rgb)).map(|channel| byte_of(encoded(channel)));
            assert_eq!(back, rgb);
        }
    }
}
