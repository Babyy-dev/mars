use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use serde_json::{Value, json};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::options::DecoderOptions;

use super::listing::Readers;
use super::mime::{Kind, MimeDb};
use super::thumbs::ThumbnailCache;

const MOST_COUNTED_ITEMS: usize = 10_000;
const PEEK_BYTES: usize = 4096;
const IMAGE_HEADER_BYTES: u64 = 256 * 1024;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

pub(super) fn details(path: &Path, mime: &MimeDb) -> io::Result<Value> {
    let folder = path.parent().unwrap_or(path);
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let thumbs = ThumbnailCache::shared();
    let entry = Readers {
        mime,
        thumbs: &thumbs,
    }
    .entry(folder, &name)?;
    let mut details = json!({
        "kind_text": mime.description(&entry.mime),
        "mime": entry.mime,
        "size": entry.size,
        "modified": crate::util::ms_since_epoch(entry.modified),
        "items": null,
        "items_more": false,
    });
    if entry.is_folder() {
        let counted = fs::read_dir(path)?.take(MOST_COUNTED_ITEMS + 1).count();
        details["items"] = json!(counted.min(MOST_COUNTED_ITEMS));
        details["items_more"] = json!(counted > MOST_COUNTED_ITEMS);
    }
    if entry.kind == Kind::Image
        && let Some((width, height)) = image_size(path, &entry.mime)
    {
        details["width"] = json!(width);
        details["height"] = json!(height);
    }
    Ok(details)
}

fn image_size(path: &Path, mime: &str) -> Option<(usize, usize)> {
    let mut head = Vec::new();
    file_contents(path)
        .ok()?
        .take(IMAGE_HEADER_BYTES)
        .read_to_end(&mut head)
        .ok()?;
    match mime {
        "image/png" => png_size(&head),
        "image/jpeg" => {
            let mut decoder =
                JpegDecoder::new_with_options(head.as_slice(), DecoderOptions::default());
            decoder.decode_headers().ok()?;
            decoder.dimensions()
        }
        _ => None,
    }
}

fn png_size(head: &[u8]) -> Option<(usize, usize)> {
    if !head.starts_with(PNG_SIGNATURE) {
        return None;
    }
    let number = |at: usize| -> Option<usize> {
        let bytes: [u8; 4] = head.get(at..at + 4)?.try_into().ok()?;
        usize::try_from(u32::from_be_bytes(bytes)).ok()
    };
    Some((number(16)?, number(20)?))
}

#[derive(Debug, thiserror::Error)]
pub(super) enum PeekError {
    #[error("only text files have a peek")]
    NotText,
    #[error("{0}")]
    Unreadable(#[from] io::Error),
}

fn file_contents(path: &Path) -> io::Result<fs::File> {
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NONBLOCK.bits().cast_signed())
        .open(path)?;
    if file.metadata()?.is_file() {
        Ok(file)
    } else {
        Err(io::Error::other("only regular files are read"))
    }
}

pub(super) fn peek(path: &Path, mime: &MimeDb) -> Result<Value, PeekError> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_default();
    if !mime.kind(mime.by_name(&name)).is_readable_text() || path.is_dir() {
        return Err(PeekError::NotText);
    }
    let mut head = Vec::with_capacity(PEEK_BYTES + 1);
    let limit = u64::try_from(PEEK_BYTES + 1).unwrap_or(u64::MAX);
    file_contents(path)?.take(limit).read_to_end(&mut head)?;
    let more = head.len() > PEEK_BYTES;
    head.truncate(PEEK_BYTES);
    let text = match String::from_utf8(head) {
        Ok(text) => text,
        Err(error) if error.utf8_error().error_len().is_some() => return Err(PeekError::NotText),
        Err(error) => {
            let valid = error.utf8_error().valid_up_to();
            let mut bytes = error.into_bytes();
            bytes.truncate(valid);
            String::from_utf8(bytes).map_err(|_| PeekError::NotText)?
        }
    };
    Ok(json!({"text": text, "more": more}))
}
