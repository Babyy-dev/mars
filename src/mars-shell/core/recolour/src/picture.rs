use std::fs::File;
use std::io::{BufWriter, Cursor};
use std::path::Path;

use jpeg_encoder::{ColorType as JpegColour, Encoder as JpegEncoder};
use png::{BitDepth, ColorType, Transformations};
use thiserror::Error;
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG_SIGNATURE: &[u8] = b"\xff\xd8\xff";
const JPEG_QUALITY: u8 = 92;
const RGB: usize = 3;
const RGBA: usize = 4;

#[derive(Debug, Error)]
pub(crate) enum PictureError {
    #[error("not a PNG or JPEG picture")]
    Unknown,
    #[error("PNG: {0}")]
    PngDecoding(#[from] png::DecodingError),
    #[error("PNG: {0}")]
    PngEncoding(#[from] png::EncodingError),
    #[error("JPEG: {0:?}")]
    JpegDecoding(zune_jpeg::errors::DecodeErrors),
    #[error("JPEG: {0}")]
    JpegEncoding(#[from] jpeg_encoder::EncodingError),
    #[error("{0}")]
    File(#[from] std::io::Error),
    #[error("a picture laid out as {0} can't be recoloured")]
    Layout(String),
    #[error("{0}x{1} is too large for a JPEG")]
    TooLarge(usize, usize),
}

pub(crate) struct Picture {
    pub width: usize,
    pub height: usize,
    pub channels: usize,
    pub samples: Vec<u8>,
}

fn grey_as_colour(samples: &[u8], with_alpha: bool) -> Vec<u8> {
    let step = if with_alpha { 2 } else { 1 };
    let channels = if with_alpha { RGBA } else { RGB };
    let mut colour = Vec::with_capacity(samples.len() / step * channels);
    for pixel in samples.chunks_exact(step) {
        colour.extend_from_slice(&[pixel[0]; RGB]);
        if with_alpha {
            colour.push(pixel[1]);
        }
    }
    colour
}

impl Picture {
    pub(crate) fn decoded(data: &[u8]) -> Result<Picture, PictureError> {
        if data.starts_with(PNG_SIGNATURE) {
            png_picture(data)
        } else if data.starts_with(JPEG_SIGNATURE) {
            jpeg_picture(data)
        } else {
            Err(PictureError::Unknown)
        }
    }

    pub(crate) fn save(&self, path: &Path) -> Result<(), PictureError> {
        let as_png = path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("png"));
        if as_png {
            self.save_png(path)
        } else {
            self.save_jpeg(path)
        }
    }

    fn save_jpeg(&self, path: &Path) -> Result<(), PictureError> {
        let too_large = || PictureError::TooLarge(self.width, self.height);
        let width = u16::try_from(self.width).map_err(|_| too_large())?;
        let height = u16::try_from(self.height).map_err(|_| too_large())?;
        let layout = if self.channels == RGBA {
            JpegColour::Rgba
        } else {
            JpegColour::Rgb
        };
        let encoder = JpegEncoder::new_file(path, JPEG_QUALITY)?;
        encoder.encode(&self.samples, width, height, layout)?;
        Ok(())
    }

    fn save_png(&self, path: &Path) -> Result<(), PictureError> {
        let too_large = || PictureError::TooLarge(self.width, self.height);
        let width = u32::try_from(self.width).map_err(|_| too_large())?;
        let height = u32::try_from(self.height).map_err(|_| too_large())?;
        let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), width, height);
        encoder.set_color(if self.channels == RGBA {
            ColorType::Rgba
        } else {
            ColorType::Rgb
        });
        encoder.set_depth(BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&self.samples)?;
        writer.finish()?;
        Ok(())
    }
}

fn png_picture(data: &[u8]) -> Result<Picture, PictureError> {
    let mut decoder = png::Decoder::new(Cursor::new(data));
    decoder.set_transformations(Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| PictureError::Layout("a size past memory".into()))?;
    let mut samples = vec![0; size];
    let frame = reader.next_frame(&mut samples)?;
    let width = usize::try_from(frame.width).expect("a PNG's width fits usize");
    let height = usize::try_from(frame.height).expect("a PNG's height fits usize");
    let (channels, samples) = match (frame.color_type, frame.bit_depth) {
        (ColorType::Rgb, BitDepth::Eight) => (RGB, samples),
        (ColorType::Rgba, BitDepth::Eight) => (RGBA, samples),
        (ColorType::Grayscale, BitDepth::Eight) => (RGB, grey_as_colour(&samples, false)),
        (ColorType::GrayscaleAlpha, BitDepth::Eight) => (RGBA, grey_as_colour(&samples, true)),
        other => return Err(PictureError::Layout(format!("{other:?}"))),
    };
    let mut samples = samples;
    samples.truncate(width * height * channels);
    Ok(Picture {
        width,
        height,
        channels,
        samples,
    })
}

fn jpeg_picture(data: &[u8]) -> Result<Picture, PictureError> {
    let options = DecoderOptions::default()
        .jpeg_set_out_colorspace(ColorSpace::RGB)
        .set_max_width(usize::from(u16::MAX))
        .set_max_height(usize::from(u16::MAX));
    let mut decoder = JpegDecoder::new_with_options(data, options);
    let samples = decoder.decode().map_err(PictureError::JpegDecoding)?;
    let (width, height) = decoder
        .dimensions()
        .ok_or_else(|| PictureError::Layout("a JPEG with no size".into()))?;
    let (channels, samples) = match decoder.get_output_colorspace() {
        Some(ColorSpace::RGB) => (RGB, samples),
        Some(ColorSpace::RGBA) => (RGBA, samples),
        Some(ColorSpace::Luma) => (RGB, grey_as_colour(&samples, false)),
        Some(ColorSpace::LumaA) => (RGBA, grey_as_colour(&samples, true)),
        other => return Err(PictureError::Layout(format!("{other:?}"))),
    };
    Ok(Picture {
        width,
        height,
        channels,
        samples,
    })
}
