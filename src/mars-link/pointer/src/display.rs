use thiserror::Error;

pub const BASELINE_DENSITY: u32 = 160;
pub const LARGEST_SIDE_PX: u32 = 16_384;
pub const DENSITIES: std::ops::RangeInclusive<u32> = 60..=1_000;
pub const ROTATIONS: [u32; 4] = [0, 90, 180, 270];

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
    pub fn px_per_logical(&self) -> f64 {
        f64::from(self.density) / f64::from(BASELINE_DENSITY)
    }

    #[must_use]
    pub fn density(&self) -> u32 {
        self.density
    }

    #[must_use]
    pub fn logical(&self, px: u32) -> u32 {
        let scaled = (u64::from(px) * u64::from(BASELINE_DENSITY) + u64::from(self.density) / 2)
            / u64::from(self.density);
        u32::try_from(scaled).unwrap_or(u32::MAX)
    }

    #[must_use]
    pub fn logical_size(&self) -> (u32, u32) {
        (self.logical(self.width), self.logical(self.height))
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
    fn nonsense_is_refused() {
        assert_eq!(Display::new(0, 10, 0, 160), Err(BadDisplay::Size(0)));
        assert_eq!(Display::new(10, 10, 45, 160), Err(BadDisplay::Rotation(45)));
        assert_eq!(Display::new(10, 10, 0, 5), Err(BadDisplay::Density(5)));
    }
}
