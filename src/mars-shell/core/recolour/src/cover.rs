use crate::arguments::Size;
use crate::picture::Picture;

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

fn span(index: usize, from: usize, to: usize) -> (usize, usize) {
    (index * from / to, (index + 1) * from / to)
}

#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "an average of u8 samples fits u8"
)]
pub(crate) fn covering(picture: Picture, size: Size) -> Picture {
    let Some(out) = covering_size(&picture, size) else {
        return picture;
    };
    let channels = picture.channels;
    let row_bytes = picture.width * channels;
    let mut samples = Vec::with_capacity(out.width * out.height * channels);
    let mut sums = vec![0_u32; channels];
    for out_y in 0..out.height {
        let (top, bottom) = span(out_y, picture.height, out.height);
        for out_x in 0..out.width {
            let (left, right) = span(out_x, picture.width, out.width);
            sums.fill(0);
            for source_y in top..bottom {
                let start = source_y * row_bytes;
                let block = &picture.samples[start + left * channels..start + right * channels];
                for pixel in block.chunks_exact(channels) {
                    for (sum, sample) in sums.iter_mut().zip(pixel) {
                        *sum += u32::from(*sample);
                    }
                }
            }
            let count = u32::try_from((bottom - top) * (right - left)).unwrap_or(u32::MAX);
            samples.extend(sums.iter().map(|sum| ((sum + count / 2) / count) as u8));
        }
    }
    Picture {
        width: out.width,
        height: out.height,
        channels,
        samples,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(width: usize, height: usize, value: u8) -> Picture {
        Picture {
            width,
            height,
            channels: 3,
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

    #[test]
    fn halving_averages_each_block() {
        let picture = Picture {
            width: 2,
            height: 2,
            channels: 1,
            samples: vec![0, 100, 200, 100],
        };
        let one = covering(
            picture,
            Size {
                width: 1,
                height: 1,
            },
        );
        assert_eq!(one.samples, [100]);
    }
}
