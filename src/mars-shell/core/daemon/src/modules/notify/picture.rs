use std::fs;
use std::io;
use std::path::Path;

use super::note::Image;

const SIDE: usize = 160;
const RGBA: usize = 4;
const RGB: usize = 3;
const OPAQUE: f32 = 255.0;
const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const PNG_RGBA_8_BIT: [u8; 5] = [8, 6, 0, 0, 0];
const PNG_FILTER_NONE: u8 = 0;
const ZLIB_HEADER: [u8; 2] = [0x78, 0x01];
const STORED_BLOCK_MAX: usize = 65535;
const EMPTY_FINAL_STORED_BLOCK: [u8; 5] = [1, 0, 0, 0xff, 0xff];
const ADLER_MODULUS: u32 = 65521;
const ADLER_BYTES_BEFORE_OVERFLOW: usize = 5552;
const CRC32_POLYNOMIAL: u32 = 0xedb8_8320;

struct Thumbnail {
    side: usize,
    rgba: Vec<u8>,
}

pub(super) fn write(image: &Image, path: &Path) -> io::Result<()> {
    let thumbnail =
        thumbnail(image).ok_or_else(|| io::Error::other("image-data doesn't add up"))?;
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, png(&thumbnail))?;
    fs::rename(&tmp, path)
}

struct Source<'a> {
    image: &'a Image,
    width: usize,
    height: usize,
    stride: usize,
    channels: usize,
}

impl Source<'_> {
    fn from_image(image: &Image) -> Option<Source<'_>> {
        let source = Source {
            image,
            width: usize::try_from(image.width).ok()?,
            height: usize::try_from(image.height).ok()?,
            stride: usize::try_from(image.rowstride).ok()?,
            channels: if image.alpha { RGBA } else { RGB },
        };
        let row = source.width * source.channels;
        let adds_up = source.width > 0
            && source.height > 0
            && source.stride >= row
            && image.data.len() >= source.stride * (source.height - 1) + row;
        adds_up.then_some(source)
    }

    fn channel(&self, x: usize, y: usize, channel: usize) -> f32 {
        if channel == RGB && self.channels == RGB {
            OPAQUE
        } else {
            f32::from(self.image.data[y * self.stride + x * self.channels + channel])
        }
    }

    fn bilinear(&self, x: f32, y: f32, channel: usize) -> f32 {
        let (left, top) = (whole(x), whole(y));
        let right = (left + 1).min(self.width - 1);
        let bottom = (top + 1).min(self.height - 1);
        let (x_weight, y_weight) = (x - left as f32, y - top as f32);
        let upper = self.channel(left, top, channel) * (1.0 - x_weight)
            + self.channel(right, top, channel) * x_weight;
        let lower = self.channel(left, bottom, channel) * (1.0 - x_weight)
            + self.channel(right, bottom, channel) * x_weight;
        upper * (1.0 - y_weight) + lower * y_weight
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "floored and clamped to a pixel index first"
)]
fn whole(coordinate: f32) -> usize {
    coordinate.floor().max(0.0) as usize
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "rounded and clamped to a byte first"
)]
fn byte(value: f32) -> u8 {
    value.round().clamp(0.0, OPAQUE) as u8
}

fn thumbnail(image: &Image) -> Option<Thumbnail> {
    let source = Source::from_image(image)?;
    let scale = (SIDE as f32 / source.width.max(source.height) as f32).min(1.0);
    let scaled_width = whole(source.width as f32 * scale).max(1);
    let scaled_height = whole(source.height as f32 * scale).max(1);
    let side = scaled_width.min(scaled_height);
    let left = (scaled_width - side) / 2;
    let top = (scaled_height - side) / 2;
    let source_point =
        |pixel: usize, last: usize| ((pixel as f32 + 0.5) / scale - 0.5).clamp(0.0, last as f32);
    let mut rgba = Vec::with_capacity(side * side * RGBA);
    for y in top..top + side {
        for x in left..left + side {
            let (source_x, source_y) = (
                source_point(x, source.width - 1),
                source_point(y, source.height - 1),
            );
            for channel in 0..RGBA {
                rgba.push(byte(source.bilinear(source_x, source_y, channel)));
            }
        }
    }
    Some(Thumbnail { side, rgba })
}

fn png(thumbnail: &Thumbnail) -> Vec<u8> {
    let side = u32::try_from(thumbnail.side).expect("a thumbnail is at most SIDE pixels wide");
    let mut header = Vec::new();
    header.extend_from_slice(&side.to_be_bytes());
    header.extend_from_slice(&side.to_be_bytes());
    header.extend_from_slice(&PNG_RGBA_8_BIT);
    let rows = unfiltered_rows(thumbnail);
    let mut out = PNG_SIGNATURE.to_vec();
    for (kind, data) in [
        (b"IHDR", header),
        (b"IDAT", zlib_stored(&rows)),
        (b"IEND", Vec::new()),
    ] {
        let length = u32::try_from(data.len()).expect("a thumbnail's chunk fits a u32 length");
        out.extend_from_slice(&length.to_be_bytes());
        let mut chunk = kind.to_vec();
        chunk.extend_from_slice(&data);
        out.extend_from_slice(&chunk);
        out.extend_from_slice(&crc32(&chunk).to_be_bytes());
    }
    out
}

fn unfiltered_rows(thumbnail: &Thumbnail) -> Vec<u8> {
    let row = thumbnail.side * RGBA;
    let mut rows = Vec::with_capacity((row + 1) * thumbnail.side);
    for pixels in thumbnail.rgba.chunks(row) {
        rows.push(PNG_FILTER_NONE);
        rows.extend_from_slice(pixels);
    }
    rows
}

fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = ZLIB_HEADER.to_vec();
    let mut blocks = data.chunks(STORED_BLOCK_MAX).peekable();
    if blocks.peek().is_none() {
        out.extend_from_slice(&EMPTY_FINAL_STORED_BLOCK);
    }
    while let Some(block) = blocks.next() {
        out.push(u8::from(blocks.peek().is_none()));
        let length = u16::try_from(block.len()).expect("a stored block is at most u16::MAX long");
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(&(!length).to_le_bytes());
        out.extend_from_slice(block);
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in data.chunks(ADLER_BYTES_BEFORE_OVERFLOW) {
        for &byte in chunk {
            a += u32::from(byte);
            b += a;
        }
        a %= ADLER_MODULUS;
        b %= ADLER_MODULUS;
    }
    (b << 16) | a
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 0 {
                crc >> 1
            } else {
                (crc >> 1) ^ CRC32_POLYNOMIAL
            };
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: i32, height: i32, alpha: bool, data: Vec<u8>) -> Image {
        let channels = if alpha { 4 } else { 3 };
        Image {
            width,
            height,
            rowstride: width * channels,
            alpha,
            bits: 8,
            channels,
            data,
        }
    }

    #[test]
    fn a_wide_picture_becomes_the_middle_square_of_its_fit() {
        let thumbnail = thumbnail(&image(400, 200, false, vec![200; 1200 * 200])).unwrap();
        assert_eq!(thumbnail.side, 80);
        assert_eq!(&thumbnail.rgba[..4], &[200, 200, 200, 255]);
        assert_eq!(&png(&thumbnail)[..8], PNG_SIGNATURE);
    }

    #[test]
    fn the_checksums_match_known_values() {
        assert_eq!(crc32(b"IEND"), 0xae42_6082);
        assert_eq!(adler32(b"Wikipedia"), 0x11e6_0398);
    }

    #[test]
    fn short_data_is_refused() {
        assert!(thumbnail(&image(10, 10, true, vec![0; 39])).is_none());
    }

    #[test]
    fn four_channels_without_alpha_are_read_as_rgb() {
        let mut claims_four = image(2, 1, false, vec![9; 6]);
        claims_four.bits = 16;
        claims_four.channels = 4;
        assert_eq!(thumbnail(&claims_four).unwrap().rgba, vec![9, 9, 9, 255]);
    }
}
