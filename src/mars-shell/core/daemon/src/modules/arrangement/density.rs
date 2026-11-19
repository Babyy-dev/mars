use super::output::Resolution;

const STEPS_PER_UNIT: u32 = 20;
const SMALLEST_STEP: u32 = 20;
const LARGEST_STEP: u32 = 60;
const SMALLEST_SCALE: f64 = 1.0;
const LARGEST_SCALE: f64 = 3.0;
const INTERNAL_PPI: f64 = 150.0;
const EXTERNAL_PPI: f64 = 110.0;
const MM_PER_INCH: f64 = 25.4;
const BELIEVABLE_WIDTH_MM: u32 = 1000;
const FOUR_K_WIDTH: u32 = 3840;
const FOUR_K_SCALE: f64 = 1.5;
const SIZES_SHOWN: usize = 5;
const SAME_SCALE: f64 = 0.001;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Distance {
    Internal,
    External,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Sizes {
    pub scales: Vec<f64>,
    pub best: usize,
    pub current: usize,
}

#[must_use]
pub(super) fn same_scale(a: f64, b: f64) -> bool {
    (a - b).abs() < SAME_SCALE
}

#[must_use]
pub(super) fn whole_pixel_scales(pixels: Resolution) -> Vec<f64> {
    (SMALLEST_STEP..=LARGEST_STEP)
        .filter(|step| {
            (pixels.width * STEPS_PER_UNIT).is_multiple_of(*step)
                && (pixels.height * STEPS_PER_UNIT).is_multiple_of(*step)
        })
        .map(|step| f64::from(step) / f64::from(STEPS_PER_UNIT))
        .collect()
}

#[must_use]
pub(super) fn best_scale(pixels: Resolution, width_mm: u32, distance: Distance) -> f64 {
    let comfortable_ppi = match distance {
        Distance::Internal => INTERNAL_PPI,
        Distance::External => EXTERNAL_PPI,
    };
    let ideal = if (1..BELIEVABLE_WIDTH_MM).contains(&width_mm) {
        f64::from(pixels.width) / (f64::from(width_mm) / MM_PER_INCH) / comfortable_ppi
    } else if pixels.width >= FOUR_K_WIDTH {
        FOUR_K_SCALE
    } else {
        SMALLEST_SCALE
    };
    let ideal = ideal.clamp(SMALLEST_SCALE, LARGEST_SCALE);
    whole_pixel_scales(pixels)
        .into_iter()
        .reduce(|a, b| {
            if (b - ideal).abs() < (a - ideal).abs() {
                b
            } else {
                a
            }
        })
        .unwrap_or(SMALLEST_SCALE)
}

#[must_use]
pub(super) fn sizes(pixels: Resolution, best: f64, current: f64) -> Sizes {
    let mut scales = whole_pixel_scales(pixels);
    if !scales.iter().any(|scale| same_scale(*scale, best)) {
        scales.push(best);
    }
    scales.sort_by(f64::total_cmp);
    let best_at = scales
        .iter()
        .position(|scale| same_scale(*scale, best))
        .expect("best is one of the scales");
    let first = best_at
        .saturating_sub(SIZES_SHOWN / 2)
        .min(scales.len().saturating_sub(SIZES_SHOWN));
    let mut shown: Vec<f64> = scales.into_iter().skip(first).take(SIZES_SHOWN).collect();
    let current_shown = shown.iter().any(|scale| same_scale(*scale, current));
    if !current_shown && shown.len() < SIZES_SHOWN {
        shown.push(current);
    } else if !current_shown {
        let farthest = farthest_from(&shown, best);
        shown[farthest] = current;
    }
    shown.sort_by(|a, b| b.total_cmp(a));
    let index_of = |wanted: f64| {
        shown
            .iter()
            .position(|scale| same_scale(*scale, wanted))
            .expect("best and the scale in use are both shown")
    };
    Sizes {
        best: index_of(best),
        current: index_of(current),
        scales: shown,
    }
}

fn farthest_from(scales: &[f64], best: f64) -> usize {
    let away = |index: usize| (scales[index] - best).abs();
    (0..scales.len())
        .reduce(|a, b| if away(b) > away(a) { b } else { a })
        .expect("five scales are shown when one is replaced")
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANEL: Resolution = Resolution {
        width: 2880,
        height: 1800,
    };
    const FOUR_K: Resolution = Resolution {
        width: 3840,
        height: 2160,
    };

    #[test]
    fn the_laptop_panel_is_best_at_one_point_six() {
        assert!(same_scale(best_scale(PANEL, 300, Distance::Internal), 1.6));
    }

    #[test]
    fn monitors_follow_their_density() {
        assert!(same_scale(best_scale(FOUR_K, 597, Distance::External), 1.5));
        assert!(same_scale(
            best_scale(FOUR_K, 697, Distance::External),
            1.25
        ));
        let quad_hd = Resolution {
            width: 2560,
            height: 1440,
        };
        assert!(same_scale(
            best_scale(quad_hd, 597, Distance::External),
            1.0
        ));
    }

    #[test]
    fn a_tv_without_a_believable_size_gets_the_fixed_guess() {
        assert!(same_scale(best_scale(FOUR_K, 0, Distance::External), 1.5));
        assert!(same_scale(
            best_scale(FOUR_K, 1600, Distance::External),
            1.5
        ));
        let full_hd = Resolution {
            width: 1920,
            height: 1080,
        };
        assert!(same_scale(best_scale(full_hd, 0, Distance::External), 1.0));
    }

    #[test]
    fn every_scale_gives_whole_logical_pixels() {
        for scale in whole_pixel_scales(PANEL) {
            let width = f64::from(PANEL.width) / scale;
            let height = f64::from(PANEL.height) / scale;
            assert!((width - width.round()).abs() < 1e-9, "{scale}");
            assert!((height - height.round()).abs() < 1e-9, "{scale}");
        }
    }

    #[test]
    fn five_sizes_around_the_best_largest_text_first() {
        let sizes = sizes(PANEL, 1.6, 1.6);
        assert_eq!(sizes.scales, [2.0, 1.8, 1.6, 1.5, 1.25]);
        assert_eq!(sizes.best, 2);
        assert_eq!(sizes.current, 2);
    }

    #[test]
    fn sizes_near_the_end_of_the_range_shift_inwards() {
        let sizes = sizes(FOUR_K, 1.0, 1.0);
        assert_eq!(sizes.scales.len(), 5);
        assert!(same_scale(sizes.scales[4], 1.0));
        assert_eq!(sizes.best, 4);
    }

    #[test]
    fn a_short_list_gains_the_scale_in_use_and_keeps_the_best() {
        let odd = Resolution {
            width: 1367,
            height: 769,
        };
        let sizes = sizes(odd, 1.0, 1.5);
        assert_eq!(sizes.scales, [1.5, 1.0]);
        assert_eq!(sizes.best, 1);
        assert_eq!(sizes.current, 0);
    }

    #[test]
    fn a_scale_in_use_off_the_list_takes_the_farthest_place() {
        let sizes = sizes(PANEL, 1.6, 3.0);
        assert_eq!(sizes.scales, [3.0, 1.8, 1.6, 1.5, 1.25]);
        assert_eq!(sizes.current, 0);
        assert_eq!(sizes.best, 2);
    }
}
