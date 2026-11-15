use std::io::Cursor;

use png::{BitDepth, ColorType, Transformations};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use super::rgb_image::{Rgb, RgbImage};

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG_SIGNATURE: &[u8] = b"\xff\xd8\xff";

#[derive(Debug, thiserror::Error)]
pub(super) enum DecodeError {
    #[error("not a PNG or JPEG image")]
    Unknown,
    #[error("PNG: {0}")]
    Png(#[from] png::DecodingError),
    #[error("JPEG: {0:?}")]
    Jpeg(zune_jpeg::errors::DecodeErrors),
    #[error("an image of {0:?} isn't drawn in colour")]
    Layout(String),
}

fn pixels_of(samples: &[u8], channels: usize, grey: bool) -> Vec<Rgb> {
    samples
        .chunks_exact(channels)
        .map(|s| if grey { [s[0]; 3] } else { [s[0], s[1], s[2]] })
        .collect()
}

fn png_image(data: &[u8]) -> Result<RgbImage, DecodeError> {
    let mut decoder = png::Decoder::new(Cursor::new(data));
    decoder.set_transformations(Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| DecodeError::Layout("a size past memory".into()))?;
    let mut samples = vec![0; size];
    let frame = reader.next_frame(&mut samples)?;
    let (channels, grey) = match (frame.color_type, frame.bit_depth) {
        (ColorType::Rgb, BitDepth::Eight) => (3, false),
        (ColorType::Rgba, BitDepth::Eight) => (4, false),
        (ColorType::Grayscale, BitDepth::Eight) => (1, true),
        (ColorType::GrayscaleAlpha, BitDepth::Eight) => (2, true),
        other => return Err(DecodeError::Layout(format!("{other:?}"))),
    };
    let width = usize::try_from(frame.width).expect("a PNG's width fits usize");
    let height = usize::try_from(frame.height).expect("a PNG's height fits usize");
    let rows = samples[..frame.line_size * height].chunks_exact(frame.line_size);
    let pixels = rows
        .flat_map(|row| pixels_of(&row[..width * channels], channels, grey))
        .collect();
    Ok(RgbImage {
        width,
        height,
        pixels,
    })
}

fn jpeg_image(data: &[u8]) -> Result<RgbImage, DecodeError> {
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(data, options);
    let samples = decoder.decode().map_err(DecodeError::Jpeg)?;
    let (width, height) = decoder
        .dimensions()
        .ok_or_else(|| DecodeError::Layout("no size".into()))?;
    let (channels, grey) = match decoder.get_output_colorspace() {
        Some(ColorSpace::RGB) => (3, false),
        Some(ColorSpace::RGBA) => (4, false),
        Some(ColorSpace::Luma) => (1, true),
        Some(ColorSpace::LumaA) => (2, true),
        other => return Err(DecodeError::Layout(format!("{other:?}"))),
    };
    Ok(RgbImage {
        width,
        height,
        pixels: pixels_of(&samples, channels, grey),
    })
}

pub(super) fn decoded(data: &[u8]) -> Result<RgbImage, DecodeError> {
    if data.starts_with(PNG_SIGNATURE) {
        png_image(data)
    } else if data.starts_with(JPEG_SIGNATURE) {
        jpeg_image(data)
    } else {
        Err(DecodeError::Unknown)
    }
}
