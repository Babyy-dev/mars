#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Spot {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PixelSpot {
    pub x: u32,
    pub y: u32,
}

impl Spot {
    #[must_use]
    pub(super) fn of(pixel: PixelSpot, width: u32, height: u32) -> Spot {
        Spot {
            x: f64::from(pixel.x) / f64::from(width),
            y: f64::from(pixel.y) / f64::from(height),
        }
    }

    #[must_use]
    pub(super) fn in_pixels(self, width: u32, height: u32) -> PixelSpot {
        PixelSpot {
            x: along(self.x, width),
            y: along(self.y, height),
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the pixel is rounded and clamped inside the image first"
)]
fn along(fraction: f64, side: u32) -> u32 {
    let last_pixel = f64::from(side.saturating_sub(1));
    (fraction * f64::from(side)).round().clamp(0.0, last_pixel) as u32
}
