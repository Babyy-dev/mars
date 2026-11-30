use std::fmt::Display;
use std::io::Cursor;
use std::ops::Range;

use png::BitDepth;
use png::ColorType;
use png::Transformations;
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG_SIGNATURE: &[u8] = b"\xff\xd8\xff";
const JXL_CODESTREAM: &[u8] = b"\xff\x0a";
const JXL_CONTAINER: &[u8] = b"\0\0\0\x0cJXL \r\n\x87\n";
const RGBA: usize = 4;
const OPAQUE: u8 = u8::MAX;

#[derive(Debug, thiserror::Error)]
pub(crate) enum PictureError {
    #[error("not a PNG, JPEG or JPEG XL image")]
    Unknown,
    #[error("PNG: {0}")]
    Png(#[from] png::DecodingError),
    #[error("writing a PNG: {0}")]
    PngEncoding(#[from] png::EncodingError),
    #[error("JPEG: {0:?}")]
    Jpeg(zune_jpeg::errors::DecodeErrors),
    #[error("JPEG XL: {0}")]
    Jxl(String),
    #[error("an image laid out as {0}")]
    Layout(String),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Picture {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) rgba: Vec<u8>,
}

impl Picture {
    pub(crate) fn decoded(data: &[u8]) -> Result<Picture, PictureError> {
        if data.starts_with(PNG_SIGNATURE) {
            png_picture(data)
        } else if data.starts_with(JPEG_SIGNATURE) {
            jpeg_picture(data)
        } else if data.starts_with(JXL_CODESTREAM) || data.starts_with(JXL_CONTAINER) {
            jxl_picture(data)
        } else {
            Err(PictureError::Unknown)
        }
    }

    #[must_use]
    pub(crate) fn shrunk(&self, longest: usize) -> Picture {
        let side = self.width.max(self.height);
        if side <= longest || side == 0 {
            return self.clone();
        }
        let width = (self.width * longest / side).max(1);
        let height = (self.height * longest / side).max(1);
        self.resized(width, height)
    }

    #[must_use]
    pub(crate) fn fitted(&self, side: usize) -> Picture {
        let longest = self.width.max(self.height).max(1);
        let width = (self.width * side / longest).max(1);
        let height = (self.height * side / longest).max(1);
        let inner = if width == self.width && height == self.height {
            self.clone()
        } else {
            self.resized(width, height)
        };
        if width == side && height == side {
            return inner;
        }
        let mut square = vec![0; side * side * RGBA];
        let left = (side - width) / 2;
        let top = (side - height) / 2;
        for (row, line) in inner.rgba.chunks_exact(width * RGBA).enumerate() {
            let start = ((top + row) * side + left) * RGBA;
            square[start..start + line.len()].copy_from_slice(line);
        }
        Picture {
            width: side,
            height: side,
            rgba: square,
        }
    }

    pub(crate) fn png(&self) -> Result<Vec<u8>, PictureError> {
        let too_large = || PictureError::Layout(format!("{}x{} pixels", self.width, self.height));
        let width = u32::try_from(self.width).map_err(|_| too_large())?;
        let height = u32::try_from(self.height).map_err(|_| too_large())?;
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(ColorType::Rgba);
        encoder.set_depth(BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&self.rgba)?;
        writer.finish()?;
        Ok(out)
    }

    fn resized(&self, width: usize, height: usize) -> Picture {
        let mut rgba = Vec::with_capacity(width * height * RGBA);
        for y in 0..height {
            let rows = span(y, height, self.height);
            for x in 0..width {
                let columns = span(x, width, self.width);
                rgba.extend_from_slice(&self.averaged(rows.clone(), columns));
            }
        }
        Picture {
            width,
            height,
            rgba,
        }
    }

    fn averaged(&self, rows: Range<usize>, columns: Range<usize>) -> [u8; RGBA] {
        let mut colour = [0_u64; 3];
        let mut alpha = 0_u64;
        let mut count = 0_u64;
        for row in rows {
            for column in columns.clone() {
                let at = (row * self.width + column) * RGBA;
                let pixel = &self.rgba[at..at + RGBA];
                let weight = u64::from(pixel[3]);
                for (total, &channel) in colour.iter_mut().zip(pixel) {
                    *total += u64::from(channel) * weight;
                }
                alpha += weight;
                count += 1;
            }
        }
        let rounded = |total: u64, over: u64| {
            (total + over / 2)
                .checked_div(over)
                .map_or(0, |mean| u8::try_from(mean).unwrap_or(u8::MAX))
        };
        [
            rounded(colour[0], alpha),
            rounded(colour[1], alpha),
            rounded(colour[2], alpha),
            rounded(alpha, count),
        ]
    }
}

fn span(at: usize, to: usize, from: usize) -> Range<usize> {
    let start = (at * from / to).min(from - 1);
    let end = ((at + 1) * from).div_ceil(to).clamp(start + 1, from);
    start..end
}

fn rgba_of(
    samples: &[u8],
    width: usize,
    height: usize,
    channels: usize,
) -> Result<Picture, PictureError> {
    if channels == 0 || width == 0 || height == 0 || samples.len() < width * height * channels {
        return Err(PictureError::Layout(format!(
            "{width}x{height} with {channels} channels"
        )));
    }
    let mut rgba = Vec::with_capacity(width * height * RGBA);
    for pixel in samples.chunks_exact(channels).take(width * height) {
        let pixel_rgba = match *pixel {
            [grey] => [grey, grey, grey, OPAQUE],
            [grey, alpha] => [grey, grey, grey, alpha],
            [red, green, blue] => [red, green, blue, OPAQUE],
            [red, green, blue, alpha, ..] => [red, green, blue, alpha],
            [] => return Err(PictureError::Layout("no channels".to_owned())),
        };
        rgba.extend_from_slice(&pixel_rgba);
    }
    Ok(Picture {
        width,
        height,
        rgba,
    })
}

fn png_picture(data: &[u8]) -> Result<Picture, PictureError> {
    let mut decoder = png::Decoder::new(Cursor::new(data));
    decoder.set_transformations(Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| PictureError::Layout("a size past memory".to_owned()))?;
    let mut samples = vec![0; size];
    let frame = reader.next_frame(&mut samples)?;
    let channels = match (frame.color_type, frame.bit_depth) {
        (ColorType::Grayscale, BitDepth::Eight) => 1,
        (ColorType::GrayscaleAlpha, BitDepth::Eight) => 2,
        (ColorType::Rgb, BitDepth::Eight) => 3,
        (ColorType::Rgba, BitDepth::Eight) => 4,
        other => return Err(PictureError::Layout(format!("{other:?}"))),
    };
    let width = widen(frame.width);
    let height = widen(frame.height);
    let mut packed = Vec::with_capacity(width * height * channels);
    for row in samples.chunks_exact(frame.line_size).take(height) {
        packed.extend_from_slice(&row[..width * channels]);
    }
    rgba_of(&packed, width, height, channels)
}

fn jpeg_picture(data: &[u8]) -> Result<Picture, PictureError> {
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(data, options);
    let samples = decoder.decode().map_err(PictureError::Jpeg)?;
    let (width, height) = decoder
        .dimensions()
        .ok_or_else(|| PictureError::Layout("no size".to_owned()))?;
    let channels = match decoder.get_output_colorspace() {
        Some(ColorSpace::Luma) => 1,
        Some(ColorSpace::LumaA) => 2,
        Some(ColorSpace::RGB) => 3,
        Some(ColorSpace::RGBA) => 4,
        other => return Err(PictureError::Layout(format!("{other:?}"))),
    };
    rgba_of(&samples, width, height, channels)
}

fn jxl_picture(data: &[u8]) -> Result<Picture, PictureError> {
    let failed = |error: &dyn Display| PictureError::Jxl(error.to_string());
    let image = jxl_oxide::JxlImage::builder()
        .read(Cursor::new(data))
        .map_err(|error| failed(&error))?;
    let render = image.render_frame(0).map_err(|error| failed(&error))?;
    let mut stream = render.stream();
    let width = widen(stream.width());
    let height = widen(stream.height());
    let channels = widen(stream.channels());
    let mut samples = vec![0.0_f32; width * height * channels];
    let written = stream.write_to_buffer(&mut samples);
    samples.truncate(written);
    let bytes: Vec<u8> = samples.iter().copied().map(byte_of).collect();
    rgba_of(&bytes, width, height, channels)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=255 and rounded first"
)]
pub(crate) fn byte_of(sample: f32) -> u8 {
    (sample.clamp(0.0, 1.0) * f32::from(u8::MAX)).round() as u8
}

fn widen(value: u32) -> usize {
    usize::try_from(value).expect("a u32 fits in usize on the build machine")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(width: usize, height: usize, pixel: [u8; 4]) -> Picture {
        Picture {
            width,
            height,
            rgba: pixel.repeat(width * height),
        }
    }

    #[test]
    fn a_wide_picture_fits_a_transparent_square() {
        let fitted = solid(4, 2, [10, 20, 30, 255]).fitted(4);
        assert_eq!((fitted.width, fitted.height), (4, 4));
        assert_eq!(&fitted.rgba[..4], &[0, 0, 0, 0]);
        assert_eq!(&fitted.rgba[4 * 4..4 * 4 + 4], &[10, 20, 30, 255]);
    }

    #[test]
    fn shrinking_averages_and_keeps_the_aspect() {
        let mut picture = solid(2, 1, [0, 0, 0, 255]);
        picture.rgba[4..8].copy_from_slice(&[200, 100, 50, 255]);
        let shrunk = picture.shrunk(1);
        assert_eq!((shrunk.width, shrunk.height), (1, 1));
        assert_eq!(shrunk.rgba, [100, 50, 25, 255]);
    }

    #[test]
    fn a_png_round_trips() {
        let picture = solid(3, 2, [1, 2, 3, 4]);
        assert_eq!(Picture::decoded(&picture.png().unwrap()).unwrap(), picture);
    }
}
