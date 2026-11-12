//! Pictures of people and groups, and a message's own photo or file, kept as files in the
//! cache (they can all be fetched again).

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use whatsapp_rust::download::{DownloadLimits, Downloadable, MediaType};
use whatsapp_rust::media::{AudioOptions, DocumentOptions, ImageOptions, VideoOptions};
use whatsapp_rust::media::{audio_message, document_message, image_message, video_message};
use whatsapp_rust::prelude::*;
use whatsapp_rust::wacore_binary::JidExt;
use whatsapp_rust::waproto::codec;
use whatsapp_rust::{Client, ProfilePictureRequest, ProfilePictureTarget, ProfilePictureType, UploadOptions};

use super::{LOOKUP, Wa, is_group, now_secs};
use crate::store::{Message, status};

const PICTURE_AGE: Duration = Duration::from_secs(7 * 24 * 3600);
/// A photo this size or smaller is fetched as it arrives, so it's there when you look.
pub const AUTO_FETCH_BYTES: u64 = 3 * 1024 * 1024;
/// Nothing bigger than this is fetched at all (a long video belongs on the phone).
const MAX_BYTES: u64 = 200 * 1024 * 1024;
/// Nor sent: the file is held in memory while it goes.
const MAX_SEND_BYTES: u64 = 64 * 1024 * 1024;

fn file_name(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect()
}

fn picture_path(pictures: &Path, who: &str) -> PathBuf {
    pictures.join(format!("{}.jpg", file_name(who)))
}

/// The picture we already hold for `who`, as a path; empty if none.
pub fn cached_picture(pictures: &Path, who: &str) -> String {
    let path = picture_path(pictures, who);
    match std::fs::metadata(&path) {
        Ok(meta) if meta.len() > 0 => path.to_string_lossy().into_owned(),
        _ => String::new(),
    }
}

/// Drops what we hold of `who`'s picture: it changed.
pub fn forget_picture(pictures: &Path, who: &str) {
    let _ = std::fs::remove_file(picture_path(pictures, who));
}

/// The small profile picture, as a file. Fetched once, then kept for a week.
pub async fn picture(wa: &Wa, client: &Client, who: &Jid) -> Option<PathBuf> {
    let path = picture_path(&wa.pictures, &who.to_non_ad_string());
    let fresh = std::fs::metadata(&path)
        .and_then(|meta| meta.modified())
        .is_ok_and(|at| at.elapsed().is_ok_and(|age| age < PICTURE_AGE));
    if fresh {
        // An empty file is "has no picture, or we may not see it": remembered too.
        return std::fs::metadata(&path).is_ok_and(|meta| meta.len() > 0).then_some(path);
    }
    let target = if who.is_group() { ProfilePictureTarget::Group(who) } else { ProfilePictureTarget::Contact(who) };
    let request = ProfilePictureRequest::new(target, ProfilePictureType::Preview);
    let found = tokio::time::timeout(LOOKUP, client.pictures().lookup(request)).await.ok()?.ok()?;
    let Some(url) = found.found().map(|picture| picture.url.clone()) else {
        let _ = std::fs::write(&path, b"");
        return None;
    };
    let fetch = tokio::task::spawn_blocking(move || -> Result<Vec<u8>> {
        Ok(ureq::get(&url).call()?.body_mut().read_to_vec()?)
    });
    let bytes = tokio::time::timeout(LOOKUP, fetch).await.ok()?.ok()?.ok()?;
    std::fs::write(&path, bytes).ok()?;
    Some(path)
}

/// A photo's, video's or sticker's size as sent, and the small preview that came with it,
/// written once to a file beside where its media goes.
pub fn dress(wa: &Wa, chat: &str, shown: &mut crate::store::Shown) {
    if !matches!(shown.kind.as_str(), "image" | "video" | "sticker") {
        return;
    }
    let Some(raw) = wa.store.raw(chat, &shown.id).ok().flatten().and_then(|(raw, _)| raw) else { return };
    let Ok(message) = codec::message_decode(&raw) else { return };
    let base = message.get_base_message();
    let (width, height, preview) = if let Some(m) = base.image_message.as_option() {
        (m.width, m.height, m.jpeg_thumbnail.as_deref())
    } else if let Some(m) = base.video_message.as_option() {
        (m.width, m.height, m.jpeg_thumbnail.as_deref())
    } else if let Some(m) = base.sticker_message.as_option() {
        (m.width, m.height, m.png_thumbnail.as_deref())
    } else {
        return;
    };
    shown.width = width.unwrap_or(0);
    shown.height = height.unwrap_or(0);
    // (a video keeps its preview as its poster; a photo needs one only until it is here)
    if let Some(preview) = preview.filter(|p| !p.is_empty())
        && (shown.media.is_empty() || shown.kind == "video")
    {
        let path = wa.media.join(file_name(chat)).join(format!("{}.thumb", file_name(&shown.id)));
        if !path.exists() {
            let _ = std::fs::create_dir_all(path.parent().unwrap_or(&wa.media));
            let _ = std::fs::write(&path, preview);
        }
        shown.thumb = path.to_string_lossy().into_owned();
    }
}

/// What of a message can be fetched: the part, the file's extension, its size.
fn downloadable(message: &wa::Message) -> Option<(&dyn Downloadable, String, u64)> {
    let base = message.get_base_message();
    let ext = |mime: Option<&str>, fallback: &str| -> String {
        let mime = mime.unwrap_or("").split(';').next().unwrap_or("");
        match mime {
            "image/jpeg" => "jpg",
            "image/png" => "png",
            "image/webp" => "webp",
            "image/gif" => "gif",
            "video/mp4" => "mp4",
            "audio/ogg" => "ogg",
            "audio/mpeg" => "mp3",
            "audio/mp4" | "audio/aac" => "m4a",
            "application/pdf" => "pdf",
            _ => fallback,
        }
        .to_string()
    };
    if let Some(m) = base.image_message.as_option() {
        return Some((m, ext(m.mimetype.as_deref(), "jpg"), m.file_length.unwrap_or(0)));
    }
    if let Some(m) = base.sticker_message.as_option() {
        return Some((m, ext(m.mimetype.as_deref(), "webp"), m.file_length.unwrap_or(0)));
    }
    if let Some(m) = base.video_message.as_option() {
        return Some((m, ext(m.mimetype.as_deref(), "mp4"), m.file_length.unwrap_or(0)));
    }
    if let Some(m) = base.audio_message.as_option() {
        return Some((m, ext(m.mimetype.as_deref(), "ogg"), m.file_length.unwrap_or(0)));
    }
    if let Some(m) = base.document_message.as_option() {
        // A document keeps the ending its sender gave it.
        let named = m.file_name.as_deref().and_then(|name| name.rsplit_once('.')).map(|(_, end)| end);
        let end = match named {
            Some(end) if !end.is_empty() && end.len() <= 5 && end.chars().all(|c| c.is_ascii_alphanumeric()) => {
                end.to_ascii_lowercase()
            }
            _ => ext(m.mimetype.as_deref(), "bin"),
        };
        return Some((m, end, m.file_length.unwrap_or(0)));
    }
    None
}

/// Whether a message's media is small enough, and of a kind, to fetch unasked.
pub fn fetch_unasked(message: &wa::Message) -> bool {
    let base = message.get_base_message();
    (base.image_message.as_option().is_some() || base.sticker_message.as_option().is_some())
        && downloadable(message).is_some_and(|(_, _, size)| size > 0 && size <= AUTO_FETCH_BYTES)
}

/// Fetches a message's photo or file and returns where it is. Asked again, it's there already.
pub async fn fetch(wa: &Wa, chat: &str, id: &str) -> Result<String> {
    let Some((raw, have)) = wa.store.raw(chat, id)? else { bail!("no such message") };
    if !have.is_empty() && Path::new(&have).exists() {
        return Ok(have);
    }
    let raw = raw.ok_or_else(|| anyhow!("this message has nothing to fetch"))?;
    let message = codec::message_decode(&raw).map_err(|e| anyhow!("stored message: {e}"))?;
    let Some((part, ext, size)) = downloadable(&message) else { bail!("this message has nothing to fetch") };
    if size > MAX_BYTES {
        bail!("too big to fetch here ({} MB)", size / (1024 * 1024));
    }
    let dir = wa.media.join(file_name(chat));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{}.{ext}", file_name(id)));
    let client = wa.client()?;
    let bytes = client
        .download(part, DownloadLimits::default())
        .await
        .map_err(|e| anyhow!("couldn't fetch it (the phone may need to send it again): {e}"))?;
    // Written whole or not at all: a half file would be shown as a broken picture.
    let partial = path.with_extension(format!("{ext}.part"));
    std::fs::write(&partial, bytes)?;
    std::fs::rename(&partial, &path)?;
    let path = path.to_string_lossy().into_owned();
    wa.store.set_media(chat, id, &path)?;
    Ok(path)
}

/// What a file is, from how it starts, else from its name.
fn mime_of(name: &str, bytes: &[u8]) -> &'static str {
    let starts = |magic: &[u8]| bytes.starts_with(magic);
    if starts(b"\xFF\xD8\xFF") {
        return "image/jpeg";
    }
    if starts(b"\x89PNG\r\n\x1a\n") {
        return "image/png";
    }
    if starts(b"GIF8") {
        return "image/gif";
    }
    if starts(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return "image/webp";
    }
    if starts(b"%PDF") {
        return "application/pdf";
    }
    if bytes.get(4..8) == Some(b"ftyp") {
        return if name.to_ascii_lowercase().ends_with(".m4a") { "audio/mp4" } else { "video/mp4" };
    }
    if starts(b"OggS") {
        return "audio/ogg";
    }
    if starts(b"ID3") || starts(b"\xFF\xFB") {
        return "audio/mpeg";
    }
    match name.rsplit_once('.').map(|(_, end)| end.to_ascii_lowercase()).as_deref() {
        Some("txt" | "md" | "log") => "text/plain",
        Some("zip") => "application/zip",
        Some("webm") => "video/webm",
        Some("mkv") => "video/x-matroska",
        Some("wav") => "audio/wav",
        Some("flac") => "audio/flac",
        Some("docx") => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("pptx") => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "application/octet-stream",
    }
}

/// Sends a file from disk: a photo or a video as one (with `caption`), anything else as a
/// document under its own name. Returns the new message's id.
pub async fn send_file(wa: &Wa, chat: &str, path: &str, caption: &str) -> Result<String> {
    let to: Jid = chat.parse().map_err(|e| anyhow!("bad chat id {chat}: {e}"))?;
    let client = wa.client()?;
    let size = std::fs::metadata(path).map_err(|e| anyhow!("{path}: {e}"))?.len();
    if size == 0 {
        bail!("that file is empty");
    }
    if size > MAX_SEND_BYTES {
        bail!("too big to send from here ({} MB)", size / (1024 * 1024));
    }
    let read = path.to_string();
    let bytes = tokio::task::spawn_blocking(move || std::fs::read(read)).await??;
    let name = Path::new(path).file_name().and_then(|name| name.to_str()).unwrap_or("file").to_string();
    let mime = mime_of(&name, &bytes);
    // A GIF or a WebP goes as a document: as a photo the phone would show a still, or nothing.
    let (kind, media_type) = match mime {
        "image/jpeg" | "image/png" => ("image", MediaType::Image),
        "video/mp4" => ("video", MediaType::Video),
        "audio/ogg" | "audio/mpeg" | "audio/mp4" | "audio/wav" | "audio/flac" => ("audio", MediaType::Audio),
        _ => ("document", MediaType::Document),
    };
    let uploaded = client.upload(bytes, media_type, UploadOptions::default()).await.map_err(|e| anyhow!("upload: {e}"))?;
    let message = match kind {
        "image" => image_message(uploaded, ImageOptions::default().with_caption(caption).with_mimetype(mime)),
        "video" => video_message(uploaded, VideoOptions::default().with_caption(caption).with_mimetype(mime)),
        "audio" => audio_message(uploaded, AudioOptions::default().with_mimetype(mime)),
        _ => document_message(
            uploaded,
            DocumentOptions::default().with_file_name(name.as_str()).with_title(name.as_str()).with_caption(caption).with_mimetype(mime),
        ),
    };
    let sent = client.send_message(to, message.clone()).await.map_err(|e| anyhow!("{e}"))?;
    let id = sent.message_id.to_string();
    let text = super::incoming::summary(&message).map_or_else(|| name.clone(), |(_, text)| text);
    let raw = codec::message_to_vec(&message);
    let stored = Message {
        chat,
        id: &id,
        sender: "",
        sender_name: "",
        from_me: true,
        ts: now_secs(),
        kind,
        text: &text,
        quoted: "",
        status: status::SENT,
        raw: Some(&raw),
    };
    wa.store.add_message(&stored, is_group(chat), true)?;
    // It's on disk already: shown from where it is, fetched again only if that goes away.
    wa.store.set_media(chat, &id, path)?;
    if let (Some(bus), Ok(Some(shown))) = (wa.bus(), wa.store.message(chat, &id)) {
        bus.message(chat, shown).await;
    }
    wa.notes.forget(chat).await;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_of_files() {
        assert_eq!(mime_of("a.bin", b"\xFF\xD8\xFF\xE0rest"), "image/jpeg");
        assert_eq!(mime_of("photo.jpg", b"\x89PNG\r\n\x1a\nrest"), "image/png"); // what it is, not what it's called
        assert_eq!(mime_of("a", b"RIFF\0\0\0\0WEBPVP8 "), "image/webp");
        assert_eq!(mime_of("a.m4a", b"\0\0\0\x20ftypM4A "), "audio/mp4");
        assert_eq!(mime_of("a.mp4", b"\0\0\0\x20ftypisom"), "video/mp4");
        assert_eq!(mime_of("notes.TXT", b"hello"), "text/plain");
        assert_eq!(mime_of("thing", b"hello"), "application/octet-stream");
        assert_eq!(file_name("12@g.us/../x"), "12_g_us____x");
    }
}
