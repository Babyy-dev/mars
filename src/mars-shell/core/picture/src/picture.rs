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

#[derive(Debug, Error)]
pub enum PictureError {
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
    #[error("a picture laid out as {0} isn't supported")]
    Layout(String),
    #[error("{0}x{1} is too large for a JPEG")]
    TooLarge(usize, usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channels {
    Grey,
    Rgb,
    Rgba,
}

impl Channels {
    #[must_use]
    pub const fn count(self) -> usize {
        match self {
            Channels::Grey => 1,
            Channels::Rgb => 3,
            Channels::Rgba => 4,
        }
    }
}

pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub channels: Channels,
    pub samples: Vec<u8>,
}

fn grey_as_colour(samples: &[u8], with_alpha: bool) -> Vec<u8> {
    let step = if with_alpha { 2 } else { 1 };
    let channels = if with_alpha {
        Channels::Rgba
    } else {
        Channels::Rgb
    };
    let mut colour = Vec::with_capacity(samples.len() / step * channels.count());
    for pixel in samples.chunks_exact(step) {
        colour.extend_from_slice(&[pixel[0]; 3]);
        if with_alpha {
            colour.push(pixel[1]);
        }
    }
    colour
}

impl Picture {
    pub fn decoded(data: &[u8]) -> Result<Picture, PictureError> {
        if data.starts_with(PNG_SIGNATURE) {
            png_picture(data)
        } else if data.starts_with(JPEG_SIGNATURE) {
            jpeg_picture(data)
        } else {
            Err(PictureError::Unknown)
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), PictureError> {
        let as_png = path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("png"));
        if as_png {
            self.save_png(path)
        } else {
            self.save_jpeg(path)
        }
    }

    pub fn save_jpeg(&self, path: &Path) -> Result<(), PictureError> {
        let too_large = || PictureError::TooLarge(self.width, self.height);
        let width = u16::try_from(self.width).map_err(|_| too_large())?;
        let height = u16::try_from(self.height).map_err(|_| too_large())?;
        let layout = match self.channels {
            Channels::Grey => JpegColour::Luma,
            Channels::Rgb => JpegColour::Rgb,
            Channels::Rgba => JpegColour::Rgba,
        };
        let encoder = JpegEncoder::new_file(path, JPEG_QUALITY)?;
        encoder.encode(&self.samples, width, height, layout)?;
        Ok(())
    }

    pub fn save_png(&self, path: &Path) -> Result<(), PictureError> {
        let too_large = || PictureError::TooLarge(self.width, self.height);
        let width = u32::try_from(self.width).map_err(|_| too_large())?;
        let height = u32::try_from(self.height).map_err(|_| too_large())?;
        let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), width, height);
        encoder.set_color(match self.channels {
            Channels::Grey => ColorType::Grayscale,
            Channels::Rgb => ColorType::Rgb,
            Channels::Rgba => ColorType::Rgba,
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
    let size = reader.output_buffer_size().ok_or_else(|| {
        let info = reader.info();
        let side = |length: u32| usize::try_from(length).unwrap_or(usize::MAX);
        PictureError::TooLarge(side(info.width), side(info.height))
    })?;
    let mut samples = vec![0; size];
    let frame = reader.next_frame(&mut samples)?;
    let width = usize::try_from(frame.width).expect("a PNG's width fits usize");
    let height = usize::try_from(frame.height).expect("a PNG's height fits usize");
    let (channels, samples) = match (frame.color_type, frame.bit_depth) {
        (ColorType::Rgb, BitDepth::Eight) => (Channels::Rgb, samples),
        (ColorType::Rgba, BitDepth::Eight) => (Channels::Rgba, samples),
        (ColorType::Grayscale, BitDepth::Eight) => (Channels::Rgb, grey_as_colour(&samples, false)),
        (ColorType::GrayscaleAlpha, BitDepth::Eight) => {
            (Channels::Rgba, grey_as_colour(&samples, true))
        }
        other => return Err(PictureError::Layout(format!("{other:?}"))),
    };
    let mut samples = samples;
    samples.truncate(width * height * channels.count());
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
        Some(ColorSpace::RGB) => (Channels::Rgb, samples),
        Some(ColorSpace::RGBA) => (Channels::Rgba, samples),
        Some(ColorSpace::Luma) => (Channels::Rgb, grey_as_colour(&samples, false)),
        Some(ColorSpace::LumaA) => (Channels::Rgba, grey_as_colour(&samples, true)),
        other => return Err(PictureError::Layout(format!("{other:?}"))),
    };
    Ok(Picture {
        width,
        height,
        channels,
        samples,
    })
}
