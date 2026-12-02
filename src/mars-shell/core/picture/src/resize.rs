use crate::picture::Picture;
use crate::size::Size;

fn span(index: usize, from: usize, to: usize) -> (usize, usize) {
    let start = index * from / to;
    let end = ((index + 1) * from / to).max(start + 1);
    (start, end)
}

impl Picture {
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "an average of u8 samples fits u8"
    )]
    pub fn resized(&self, size: Size) -> Picture {
        let channels = self.channels.count();
        let row_bytes = self.width * channels;
        let mut samples = Vec::with_capacity(size.width * size.height * channels);
        let mut sums = vec![0_u64; channels];
        for out_y in 0..size.height {
            let (top, bottom) = span(out_y, self.height, size.height);
            for out_x in 0..size.width {
                let (left, right) = span(out_x, self.width, size.width);
                sums.fill(0);
                for source_y in top..bottom {
                    let start = source_y * row_bytes;
                    let block = &self.samples[start + left * channels..start + right * channels];
                    for pixel in block.chunks_exact(channels) {
                        for (sum, sample) in sums.iter_mut().zip(pixel) {
                            *sum += u64::from(*sample);
                        }
                    }
                }
                let count = u64::try_from((bottom - top) * (right - left)).unwrap_or(u64::MAX);
                samples.extend(sums.iter().map(|sum| ((sum + count / 2) / count) as u8));
            }
        }
        Picture {
            width: size.width,
            height: size.height,
            channels: self.channels,
            samples,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture::Channels;

    #[test]
    fn halving_averages_each_block() {
        let picture = Picture {
            width: 2,
            height: 2,
            channels: Channels::Grey,
            samples: vec![0, 100, 200, 100],
        };
        let one = picture.resized(Size {
            width: 1,
            height: 1,
        });
        assert_eq!(one.samples, [100]);
    }

    #[test]
    fn enlarging_repeats_each_pixel() {
        let picture = Picture {
            width: 2,
            height: 1,
            channels: Channels::Grey,
            samples: vec![10, 250],
        };
        let wide = picture.resized(Size {
            width: 4,
            height: 2,
        });
        assert_eq!(wide.samples, [10, 10, 250, 250, 10, 10, 250, 250]);
    }
}
