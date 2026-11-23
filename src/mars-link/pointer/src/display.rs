use thiserror::Error;

pub const BASELINE_DENSITY: u32 = 160;
pub const LARGEST_SIDE_PX: u32 = 16_384;
pub const DENSITIES: std::ops::RangeInclusive<u32> = 60..=1_000;
pub const ROTATIONS: [u32; 4] = [0, 90, 180, 270];
pub const SCALE_STEPS_PER_UNIT: u32 = 120;
const SMALLEST_SCALE_STEPS: u32 = SCALE_STEPS_PER_UNIT;
const LARGEST_SCALE_STEPS: u32 = 4 * SCALE_STEPS_PER_UNIT;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Display {
    width: u32,
    height: u32,
    rotation: u32,
    density: u32,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum BadDisplay {
    #[error("a side of {0} px is not a screen")]
    Size(u32),
    #[error("{0} is not a rotation")]
    Rotation(u32),
    #[error("a density of {0} dpi is not believable")]
    Density(u32),
}

impl Display {
    pub fn new(width: u32, height: u32, rotation: u32, density: u32) -> Result<Self, BadDisplay> {
        for side in [width, height] {
            if side == 0 || side > LARGEST_SIDE_PX {
                return Err(BadDisplay::Size(side));
            }
        }
        if !ROTATIONS.contains(&rotation) {
            return Err(BadDisplay::Rotation(rotation));
        }
        if !DENSITIES.contains(&density) {
            return Err(BadDisplay::Density(density));
        }
        Ok(Display {
            width,
            height,
            rotation,
            density,
        })
    }

    #[must_use]
    pub fn width_px(&self) -> f64 {
        f64::from(self.width)
    }

    #[must_use]
    pub fn height_px(&self) -> f64 {
        f64::from(self.height)
    }

    #[must_use]
    pub fn rotation(&self) -> u32 {
        self.rotation
    }

    #[must_use]
    pub fn density(&self) -> u32 {
        self.density
    }

    #[must_use]
    pub fn scale_steps(&self) -> u32 {
        let wanted = self.density * SCALE_STEPS_PER_UNIT / BASELINE_DENSITY;
        let wanted = wanted.clamp(SMALLEST_SCALE_STEPS, LARGEST_SCALE_STEPS);
        (0..=LARGEST_SCALE_STEPS)
            .flat_map(|distance| [wanted.checked_sub(distance), wanted.checked_add(distance)])
            .flatten()
            .filter(|steps| (SMALLEST_SCALE_STEPS..=LARGEST_SCALE_STEPS).contains(steps))
            .find(|&steps| self.whole_logical(steps))
            .unwrap_or(SMALLEST_SCALE_STEPS)
    }

    fn whole_logical(&self, steps: u32) -> bool {
        [self.width, self.height]
            .into_iter()
            .all(|side| u64::from(side) * u64::from(SCALE_STEPS_PER_UNIT) % u64::from(steps) == 0)
    }

    #[must_use]
    pub fn px_per_logical(&self) -> f64 {
        f64::from(self.density) / f64::from(BASELINE_DENSITY)
    }

    #[must_use]
    pub fn scale(&self, units: Units) -> PointScale {
        match units {
            Units::Android => PointScale {
                points: BASELINE_DENSITY,
                px: self.density,
            },
            Units::ExtendedOutput => PointScale {
                points: SCALE_STEPS_PER_UNIT,
                px: self.scale_steps(),
            },
        }
    }

    #[must_use]
    pub fn size(&self, units: Units) -> (u32, u32) {
        let scale = self.scale(units);
        (scale.points(self.width), scale.points(self.height))
    }

    #[must_use]
    pub fn logical_size(&self) -> (u32, u32) {
        self.size(Units::Android)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Units {
    Android,
    ExtendedOutput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointScale {
    points: u32,
    px: u32,
}

impl PointScale {
    #[must_use]
    pub fn points(self, px: u32) -> u32 {
        let scaled =
            (u64::from(px) * u64::from(self.points) + u64::from(self.px) / 2) / u64::from(self.px);
        u32::try_from(scaled).unwrap_or(u32::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tablet_turned_on_its_side_swaps_its_logical_size() {
        let landscape = Display::new(2800, 1752, 0, 320).expect("valid");
        let portrait = Display::new(1752, 2800, 90, 320).expect("valid");
        assert_eq!(landscape.logical_size(), (1400, 876));
        assert_eq!(portrait.logical_size(), (876, 1400));
        assert!((portrait.px_per_logical() - 2.0).abs() < f64::EPSILON);
    }

    #[test]
    fn the_logical_size_is_the_one_android_reports() {
        let phone = Display::new(1080, 2400, 0, 420).expect("valid");
        assert_eq!(phone.logical_size(), (411, 914));
        let fold = Display::new(2176, 1812, 0, 420).expect("valid");
        assert_eq!(fold.logical_size(), (829, 690));
    }

    #[test]
    fn an_extended_screen_is_measured_in_the_points_of_its_output() {
        let phone = Display::new(1080, 2400, 0, 420).expect("valid");
        assert_eq!(phone.size(Units::ExtendedOutput), (405, 900));
        let fold = Display::new(2176, 1812, 0, 420).expect("valid");
        let steps = fold.scale_steps();
        assert_eq!(
            fold.size(Units::ExtendedOutput),
            (
                2176 * SCALE_STEPS_PER_UNIT / steps,
                1812 * SCALE_STEPS_PER_UNIT / steps
            )
        );
    }

    #[test]
    fn the_output_scale_moves_to_one_that_gives_whole_logical_pixels() {
        let phone = Display::new(1080, 2400, 0, 420).expect("valid");
        assert_eq!(phone.scale_steps(), 320);
        let odd = Display::new(1440, 3120, 0, 560).expect("valid");
        assert!(odd.whole_logical(odd.scale_steps()));
        let prime = Display::new(1081, 2401, 0, 420).expect("valid");
        assert_eq!(prime.scale_steps(), SMALLEST_SCALE_STEPS);
    }

    #[test]
    fn low_and_high_densities_are_clamped() {
        let low = Display::new(800, 600, 0, 100).expect("valid");
        let high = Display::new(3840, 2400, 0, 900).expect("valid");
        assert_eq!(low.scale_steps(), SMALLEST_SCALE_STEPS);
        assert!(high.scale_steps() <= LARGEST_SCALE_STEPS);
    }

    #[test]
    fn nonsense_is_refused() {
        assert_eq!(Display::new(0, 10, 0, 160), Err(BadDisplay::Size(0)));
        assert_eq!(Display::new(10, 10, 45, 160), Err(BadDisplay::Rotation(45)));
        assert_eq!(Display::new(10, 10, 0, 5), Err(BadDisplay::Density(5)));
    }
}
