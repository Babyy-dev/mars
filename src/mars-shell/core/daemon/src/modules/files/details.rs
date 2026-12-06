use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use serde_json::{Value, json};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::options::DecoderOptions;

use super::listing::{Contents, Entry, Readers};
use super::markdown;
use super::mime::{self, Kind, MimeDb};
use super::photo;
use super::sniff;
use super::thumbs::ThumbnailCache;

const MOST_COUNTED_ITEMS: usize = 10_000;
const PEEK_BYTES: usize = 16 * 1024;
const WHOLE_TEXT_BYTES: usize = 256 * 1024;
const SNIFF_BYTES: u64 = 32 * 1024;
const IMAGE_HEADER_BYTES: u64 = 256 * 1024;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const GIF_LOOPING: &[u8] = b"NETSCAPE2.0";

pub(super) fn details(path: &Path, mime: &MimeDb) -> io::Result<Value> {
    let folder = path.parent().unwrap_or(path);
    let name = path.file_name().unwrap_or_default();
    let thumbs = ThumbnailCache::shared();
    let entry = Readers {
        mime,
        thumbs: &thumbs,
    }
    .entry(folder, name)?;
    let (shown_mime, textual) = by_contents(path, &entry, mime);
    let kind = if shown_mime == entry.mime {
        entry.kind
    } else {
        mime.kind(&shown_mime)
    };
    let mut details = json!({
        "kind_text": mime.description(&shown_mime),
        "mime": shown_mime,
        "kind": kind.as_str(),
        "textual": textual,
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
        && let Some(head) = image_head(path)
    {
        if let Some((width, height)) = image_size(&head, &entry.mime) {
            details["width"] = json!(width);
            details["height"] = json!(height);
        }
        details["animated"] = json!(is_animated(&head, &entry.mime));
        if let Some(photo) = file_contents(path).ok().and_then(photo::facts) {
            details["photo"] = photo;
        }
    }
    Ok(details)
}

fn by_contents(path: &Path, entry: &Entry, mime: &MimeDb) -> (String, bool) {
    let textual = entry.contents == Contents::Text;
    if !textual && entry.mime != mime::UNKNOWN {
        return (entry.mime.clone(), false);
    }
    let Ok(head) = file_contents(path).and_then(|file| {
        let mut head = Vec::new();
        file.take(SNIFF_BYTES).read_to_end(&mut head)?;
        Ok(head)
    }) else {
        return (entry.mime.clone(), false);
    };
    if text_of(head.clone()).is_some() {
        let named = if textual {
            entry.mime.as_str()
        } else {
            "text/plain"
        };
        return (named.to_string(), true);
    }
    let found = sniff::sniffed(mime.folders(), &head);
    (found.unwrap_or_else(|| entry.mime.clone()), false)
}

pub(super) fn image_head(path: &Path) -> Option<Vec<u8>> {
    let mut head = Vec::new();
    file_contents(path)
        .ok()?
        .take(IMAGE_HEADER_BYTES)
        .read_to_end(&mut head)
        .ok()?;
    Some(head)
}

fn is_animated(head: &[u8], mime: &str) -> bool {
    match mime {
        "image/gif" => gif_frames_beyond_one(head),
        "image/webp" => {
            head.get(12..16) == Some(b"VP8X") && head.get(20).is_some_and(|flags| flags & 0x02 != 0)
        }
        "image/png" | "image/apng" => png_has_animation(head),
        _ => false,
    }
}

fn png_has_animation(head: &[u8]) -> bool {
    let mut at = PNG_SIGNATURE.len();
    while let Some(header) = head.get(at..at + 8) {
        let length = u32::from_be_bytes([header[0], header[1], header[2], header[3]]);
        match &header[4..8] {
            b"acTL" => return true,
            b"IDAT" => return false,
            _ => {}
        }
        at = at
            .saturating_add(12)
            .saturating_add(usize::try_from(length).unwrap_or(usize::MAX));
    }
    false
}

fn gif_frames_beyond_one(head: &[u8]) -> bool {
    head.windows(GIF_LOOPING.len())
        .any(|window| window == GIF_LOOPING)
        || head
            .windows(2)
            .filter(|window| window == b"\x21\xf9")
            .nth(1)
            .is_some()
}

pub(super) fn image_size(head: &[u8], mime: &str) -> Option<(usize, usize)> {
    match mime {
        "image/png" => png_size(head),
        "image/jpeg" => {
            let mut decoder = JpegDecoder::new_with_options(head, DecoderOptions::default());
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

pub(super) fn file_contents(path: &Path) -> io::Result<fs::File> {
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

pub(super) fn peek(path: &Path, whole: bool, mime: &MimeDb) -> Result<Value, PeekError> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_default();
    let by_name = mime.by_name(&name);
    if !(mime.is_textual(by_name) || by_name == mime::UNKNOWN) || path.is_dir() {
        return Err(PeekError::NotText);
    }
    let shown_bytes = if whole { WHOLE_TEXT_BYTES } else { PEEK_BYTES };
    let mut head = Vec::with_capacity(shown_bytes + 1);
    let limit = u64::try_from(shown_bytes + 1).unwrap_or(u64::MAX);
    file_contents(path)?.take(limit).read_to_end(&mut head)?;
    let more = head.len() > shown_bytes;
    head.truncate(shown_bytes);
    let text = text_of(head).ok_or(PeekError::NotText)?;
    let is_markdown = by_name == mime::MARKDOWN;
    let text = if is_markdown {
        markdown::as_html(&text)
    } else {
        text
    };
    Ok(json!({"text": text, "more": more, "markdown": is_markdown}))
}

fn text_of(head: Vec<u8>) -> Option<String> {
    if head.contains(&0) {
        return None;
    }
    match String::from_utf8(head) {
        Ok(text) => Some(text),
        Err(error) if error.utf8_error().error_len().is_some() => None,
        Err(error) => {
            let valid = error.utf8_error().valid_up_to();
            let mut bytes = error.into_bytes();
            bytes.truncate(valid);
            String::from_utf8(bytes).ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mars-details-{name}-{}", std::process::id()));
        if dir.exists() {
            fs::remove_dir_all(&dir).unwrap();
        }
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn system_types() -> MimeDb {
        MimeDb::from_folders(vec![PathBuf::from("/usr/share/mime")])
    }

    #[test]
    fn a_text_name_over_other_contents_takes_the_contents_type() {
        let dir = scratch("sniff");
        let types = system_types();
        let log = dir.join("app.log");
        fs::write(&log, "started\nready\n").unwrap();
        let disguised = dir.join("film.log");
        fs::write(&disguised, b"\x1aE\xdf\xa3\xa3B\x86\x81\x01B\xf7\x81\x01B\xf2\x81\x04B\xf3\x81\x08B\x82\x88matroska").unwrap();
        let unnamed = dir.join("NOTES");
        fs::write(&unnamed, "plain words").unwrap();
        let said = details(&log, &types).unwrap();
        assert_eq!(
            (said["kind"].as_str(), said["textual"].as_bool()),
            (Some("code"), Some(true))
        );
        let said = details(&disguised, &types).unwrap();
        assert_eq!(
            (said["kind"].as_str(), said["textual"].as_bool()),
            (Some("video"), Some(false))
        );
        assert!(peek(&disguised, false, &types).is_err());
        let said = details(&unnamed, &types).unwrap();
        assert_eq!(
            (said["mime"].as_str(), said["textual"].as_bool()),
            (Some("text/plain"), Some(true))
        );
        assert_eq!(
            peek(&unnamed, false, &types).unwrap()["text"],
            "plain words"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn quick_look_reads_more_than_the_preview_and_says_when_there_is_more() {
        let dir = scratch("whole");
        let types = system_types();
        let log = dir.join("long.log");
        fs::write(&log, "a line of words\n".repeat(WHOLE_TEXT_BYTES / 8)).unwrap();
        let preview = peek(&log, false, &types).unwrap();
        let quick_look = peek(&log, true, &types).unwrap();
        assert_eq!(preview["text"].as_str().unwrap().len(), PEEK_BYTES);
        assert_eq!(quick_look["text"].as_str().unwrap().len(), WHOLE_TEXT_BYTES);
        assert_eq!(
            (preview["more"].as_bool(), quick_look["more"].as_bool()),
            (Some(true), Some(true))
        );
        let notes = dir.join("notes.md");
        fs::write(&notes, "# Notes\n\nWords.\n").unwrap();
        let page = peek(&notes, true, &types).unwrap();
        assert_eq!(
            (page["markdown"].as_bool(), page["more"].as_bool()),
            (Some(true), Some(false))
        );
        assert_eq!(page["text"], "<h1>Notes</h1>\n<p>Words.</p>\n");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn animated_pictures_are_told_apart() {
        let looping = b"GIF89a\x01\x00\x01\x00\x00\x00\x00!\xff\x0bNETSCAPE2.0\x03\x01\x00\x00\x00";
        assert!(is_animated(looping, "image/gif"));
        assert!(!is_animated(
            b"GIF89a\x01\x00\x01\x00\x00\x00\x00!\xf9\x04",
            "image/gif"
        ));
        let mut png = PNG_SIGNATURE.to_vec();
        png.extend_from_slice(b"\0\0\0\x0dIHDR0123456789abcCRC!\0\0\0\x08acTL");
        assert!(is_animated(&png, "image/png"));
        let mut still = PNG_SIGNATURE.to_vec();
        still.extend_from_slice(b"\0\0\0\x0dIHDR0123456789abcCRC!\0\0\0\x00IDAT");
        assert!(!is_animated(&still, "image/png"));
        let mut webp = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0".to_vec();
        webp.push(0x02);
        assert!(is_animated(&webp, "image/webp"));
    }
}
