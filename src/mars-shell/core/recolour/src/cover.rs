use mars_picture::{Picture, Size};

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a positive side, rounded first, far below f64's exact range"
)]
fn covering_size(picture: &Picture, size: Size) -> Option<Size> {
    let across = size.width as f64 / picture.width as f64;
    let down = size.height as f64 / picture.height as f64;
    let scale = across.max(down);
    if scale >= 1.0 {
        return None;
    }
    let scaled = |length: usize| ((length as f64 * scale).round() as usize).max(1);
    Some(Size {
        width: scaled(picture.width),
        height: scaled(picture.height),
    })
}

#[must_use]
pub(crate) fn covering(picture: Picture, size: Size) -> Picture {
    match covering_size(&picture, size) {
        Some(out) => picture.resized(out),
        None => picture,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mars_picture::Channels;

    fn flat(width: usize, height: usize, value: u8) -> Picture {
        Picture {
            width,
            height,
            channels: Channels::Rgb,
            samples: vec![value; width * height * 3],
        }
    }

    #[test]
    fn a_large_picture_shrinks_to_cover_the_box_keeping_its_shape() {
        let small = covering(
            flat(4000, 2000, 90),
            Size {
                width: 800,
                height: 500,
            },
        );
        assert_eq!((small.width, small.height), (1000, 500));
        assert!(small.samples.iter().all(|sample| *sample == 90));
    }

    #[test]
    fn a_small_picture_is_never_enlarged() {
        let same = covering(
            flat(600, 300, 7),
            Size {
                width: 800,
                height: 500,
            },
        );
        assert_eq!((same.width, same.height), (600, 300));
    }
}
