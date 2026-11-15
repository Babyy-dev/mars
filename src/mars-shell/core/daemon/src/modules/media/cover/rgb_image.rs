pub(super) type Rgb = [u8; 3];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RgbImage {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Rgb>,
}

impl RgbImage {
    #[must_use]
    pub(super) fn at(&self, x: usize, y: usize) -> Rgb {
        self.pixels[y * self.width + x]
    }
}
