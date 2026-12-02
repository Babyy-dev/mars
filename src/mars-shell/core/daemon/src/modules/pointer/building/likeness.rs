use resvg::tiny_skia::Pixmap;

use super::render::rendered;
use super::shape::DrawnFrame;
use super::xcursor::CursorImage;

const MATCH_TOLERANCE: f64 = 0.10;
const LARGEST_PIXEL_DIFFERENCE: u8 = 115;

struct AlphaDifference {
    share_of_coverage: f64,
    largest_pixel: u8,
}

#[must_use]
pub(super) fn drawn_like(frames: &[DrawnFrame], images: &[CursorImage]) -> bool {
    frames.len() == images.len()
        && frames.iter().zip(images).all(|(frame, image)| {
            let drawn = rendered(&frame.tree, image.width(), image.height());
            let difference = alpha_difference(&drawn, &image.pixels);
            difference.share_of_coverage <= MATCH_TOLERANCE
                && difference.largest_pixel <= LARGEST_PIXEL_DIFFERENCE
        })
}

fn alpha_difference(drawn: &Pixmap, ready: &Pixmap) -> AlphaDifference {
    let mut differing: u64 = 0;
    let mut covered: u64 = 0;
    let mut largest_pixel = 0;
    for (drawn_pixel, ready_pixel) in drawn.pixels().iter().zip(ready.pixels()) {
        let (drawn_alpha, ready_alpha) = (drawn_pixel.alpha(), ready_pixel.alpha());
        let pixel_difference = drawn_alpha.abs_diff(ready_alpha);
        differing += u64::from(pixel_difference);
        covered += u64::from(drawn_alpha.max(ready_alpha));
        largest_pixel = largest_pixel.max(pixel_difference);
    }
    let share_of_coverage = if covered == 0 {
        0.0
    } else {
        differing as f64 / covered as f64
    };
    AlphaDifference {
        share_of_coverage,
        largest_pixel,
    }
}
