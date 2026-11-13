//! Pictures of people and groups, and a message's own photo or file, kept as files in the
//! cache (they can all be fetched again).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};
use log::warn;
use tokio::sync::watch;
use whatsapp_rust::download::{DownloadLimits, Downloadable, MediaType};
use whatsapp_rust::media::{AudioOptions, DocumentOptions, ImageOptions, VideoOptions};
use whatsapp_rust::media::{audio_message, document_message, image_message, video_message};
use whatsapp_rust::prelude::*;
use whatsapp_rust::wacore_binary::JidExt;
use whatsapp_rust::waproto::codec;
use whatsapp_rust::{
    Client, MediaReuploadRequest, MessageId, MessageRef, ProfilePictureRequest, ProfilePictureTarget, ProfilePictureType,
    UploadOptions,
};
use whatsapp_rust::wacore::media_retry::MediaRetryResult;

use super::{LOOKUP, Wa, is_group, now_secs, stream};
use crate::store::{Message, status};

const PICTURE_AGE: Duration = Duration::from_secs(7 * 24 * 3600);
/// A photo this size or smaller is fetched as it arrives, so it's there when you look.
pub const AUTO_FETCH_BYTES: u64 = 3 * 1024 * 1024;
/// Nothing bigger than this is fetched at all (a long video belongs on the phone).
const MAX_BYTES: u64 = 200 * 1024 * 1024;
/// Nor sent: the file is held in memory while it goes.
const MAX_SEND_BYTES: u64 = 64 * 1024 * 1024;

pub fn file_name(id: &str) -> String {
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
/// written once to a file beside where its media goes; how long a video or a voice message
/// lasts, how big a file is, a GIF, a sticker that moves.
pub fn dress(wa: &Wa, chat: &str, shown: &mut crate::store::Shown) {
    // (a file the cache has since lost is fetched again)
    if !shown.media.is_empty() && !Path::new(&shown.media).exists() {
        shown.media.clear();
    }
    if !matches!(shown.kind.as_str(), "image" | "video" | "sticker" | "voice" | "audio" | "document") {
        return;
    }
    let Some(raw) = wa.store.raw(chat, &shown.id).ok().flatten().and_then(|(raw, _)| raw) else { return };
    let Ok(message) = codec::message_decode(&raw) else { return };
    let base = message.get_base_message();
    if let Some((_, _, size)) = downloadable(&message) {
        shown.size = size;
    }
    shown.album = super::incoming::album_of(&message);
    if let Some(m) = base.audio_message.as_option() {
        shown.seconds = m.seconds.unwrap_or(0);
    }
    if let Some(m) = base.video_message.as_option() {
        shown.seconds = m.seconds.unwrap_or(0);
        shown.gif = m.gif_playback == Some(true);
        if !shown.media.is_empty() {
            let poster = poster_path(Path::new(&shown.media));
            if poster.exists() {
                shown.poster = poster.to_string_lossy().into_owned();
            }
        }
    }
    if let Some(m) = base.sticker_message.as_option() {
        shown.animated = m.is_animated == Some(true);
    }
    shown.streams = sidecar_of(&message).is_some();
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
        shown.thumb = keep_thumb(wa, chat, &shown.id, preview);
    }
}

/// The small preview that came with a message, as a file beside where its media goes
/// (written once): its path.
pub fn keep_thumb(wa: &Wa, chat: &str, id: &str, preview: &[u8]) -> String {
    let path = wa.media.join(file_name(chat)).join(format!("{}.thumb", file_name(id)));
    if !path.exists() {
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(&wa.media));
        let _ = std::fs::write(&path, preview);
    }
    path.to_string_lossy().into_owned()
}

/// A photo or a video as the other side sees it before fetching it.
#[derive(Default)]
struct Looked {
    width: u32,
    height: u32,
    seconds: u32,
    /// A small JPEG (WhatsApp's are about 100 px across).
    preview: Option<Vec<u8>>,
}

/// Its shape (the right way up), its length, and a small preview, by ffprobe and ffmpeg.
fn look_at(path: &str) -> Looked {
    use std::process::{Command, Stdio};
    let mut looked = Looked::default();
    let probed = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries"])
        .args(["stream=width,height:stream_side_data=rotation:format=duration", "-of", "default=nw=1"])
        .arg(path)
        .stdin(Stdio::null())
        .output();
    if let Ok(out) = probed {
        let mut turned = false;
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            match line.split_once('=') {
                Some(("width", v)) => looked.width = v.parse().unwrap_or(0),
                Some(("height", v)) => looked.height = v.parse().unwrap_or(0),
                Some(("duration", v)) => looked.seconds = v.parse::<f64>().map_or(0, |s| s.round() as u32),
                Some(("rotation", v)) => turned = matches!(v.trim_start_matches('-'), "90" | "270"),
                _ => {}
            }
        }
        if turned {
            (looked.width, looked.height) = (looked.height, looked.width);
        }
    }
    let preview = Command::new("ffmpeg")
        .args(["-v", "error", "-i", path, "-frames:v", "1", "-vf", "scale=100:-2", "-f", "image2", "-c:v", "mjpeg"])
        .args(["-q:v", "6", "pipe:1"])
        .stdin(Stdio::null())
        .output();
    looked.preview = preview.ok().map(|out| out.stdout).filter(|jpeg| jpeg.starts_with(b"\xFF\xD8"));
    looked
}

/// Where a fetched video's first frame goes.
fn poster_path(video: &Path) -> PathBuf {
    video.with_extension("poster.jpg")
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
    let gif = base.video_message.as_option().is_some_and(|video| video.gif_playback == Some(true));
    (base.image_message.as_option().is_some() || base.sticker_message.as_option().is_some() || gif)
        && downloadable(message).is_some_and(|(_, _, size)| size > 0 && size <= AUTO_FETCH_BYTES)
}

/// A fetch under way: where its file grows, whether it is checked as it comes, and (once
/// it is over) how it ended.
pub struct Flight {
    pub partial: PathBuf,
    pub checks: bool,
    over: watch::Sender<Option<Result<String, String>>>,
}

impl Flight {
    async fn landed(&self) -> Result<String> {
        let mut over = self.over.subscribe();
        loop {
            if let Some(result) = over.borrow_and_update().clone() {
                return result.map_err(|e| anyhow!(e));
            }
            if over.changed().await.is_err() {
                bail!("the fetch was dropped");
            }
        }
    }
}

/// What checks a video or voice message as it comes, if it came with that.
fn sidecar_of(message: &wa::Message) -> Option<stream::Sidecar> {
    let base = message.get_base_message();
    let (part, tags): (&dyn Downloadable, Option<&[u8]>) = if let Some(m) = base.video_message.as_option() {
        (m, m.streaming_sidecar.as_deref())
    } else if let Some(m) = base.audio_message.as_option() {
        (m, m.streaming_sidecar.as_deref())
    } else {
        return None;
    };
    stream::Sidecar::new(part.media_key()?, part.app_info(), tags?)
}

/// The message's file, if it is here already.
fn have(wa: &Wa, chat: &str, id: &str) -> Result<Option<String>> {
    let Some((_raw, have)) = wa.store.raw(chat, id)? else { bail!("no such message") };
    Ok((!have.is_empty() && Path::new(&have).exists()).then_some(have))
}

fn flight_key(chat: &str, id: &str) -> String {
    format!("{chat}/{id}")
}

/// Fetches a message's photo or file and returns where it is. Asked again, it's there
/// already; asked while it is being fetched, it waits for that. asked: you asked for it
/// (opened it): if the server no longer has it, the phone is asked to send it again, as
/// WhatsApp does on a tap; a fetch nobody asked for (a photo scrolled into view) never asks.
pub async fn fetch(wa: &Wa, chat: &str, id: &str, asked: bool) -> Result<String> {
    if let Some(path) = have(wa, chat, id)? {
        return Ok(path);
    }
    let under_way = wa.fetches.lock().unwrap().get(&flight_key(chat, id)).cloned();
    match under_way {
        Some(flight) => flight.landed().await,
        None => run(wa, chat, id, None, asked).await,
    }
}

/// A video to play as it comes: where its file grows (or is, whole), whether it is whole,
/// and whether it is checked as it comes (else it plays only once whole). Returns at once;
/// the fetch goes on, told by Progress and Checked, and the message comes again when done.
pub async fn stream(wa: &Wa, chat: &str, id: &str) -> Result<(String, bool, bool)> {
    if let Some(path) = have(wa, chat, id)? {
        return Ok((path, true, true));
    }
    let under_way = wa.fetches.lock().unwrap().get(&flight_key(chat, id)).cloned();
    if let Some(flight) = under_way {
        return Ok((flight.partial.to_string_lossy().into_owned(), false, flight.checks));
    }
    let (owned, chat_id, message_id) = (wa.arc()?, chat.to_string(), id.to_string());
    let (started, start) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        if let Err(e) = run(&owned, &chat_id, &message_id, Some(started), true).await {
            warn!("fetching {message_id}: {e}");
        }
    });
    match start.await {
        Ok(flight) => Ok((flight.partial.to_string_lossy().into_owned(), false, flight.checks)),
        // (over before it began: it was here already, or it couldn't start)
        Err(_) => match have(wa, chat, id)? {
            Some(path) => Ok((path, true, true)),
            None => bail!("couldn't fetch it"),
        },
    }
}

/// The fetch itself: decrypted as it comes, straight to a file (a video is never held
/// whole in memory), checked as it comes where it can be, and told as it goes. The file
/// is there whole or not at all (a half file would be shown as a broken picture); the
/// message is announced again once it is.
async fn run(
    wa: &Wa,
    chat: &str,
    id: &str,
    started: Option<tokio::sync::oneshot::Sender<Arc<Flight>>>,
    asked: bool,
) -> Result<String> {
    let Some((raw, _)) = wa.store.raw(chat, id)? else { bail!("no such message") };
    let raw = raw.ok_or_else(|| anyhow!("this message has nothing to fetch"))?;
    let mut message = codec::message_decode(&raw).map_err(|e| anyhow!("stored message: {e}"))?;
    let Some((_, ext, size)) = downloadable(&message) else { bail!("this message has nothing to fetch") };
    if size > MAX_BYTES {
        bail!("too big to fetch here ({} MB)", size / (1024 * 1024));
    }
    let dir = wa.media.join(file_name(chat));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{}.{ext}", file_name(id)));
    let client = wa.client()?;
    let partial = path.with_extension(format!("{ext}.part"));
    let sidecar = sidecar_of(&message);
    let flight = Arc::new(Flight {
        partial: partial.clone(),
        checks: sidecar.is_some(),
        over: watch::channel(None).0,
    });
    let key = flight_key(chat, id);
    wa.fetches.lock().unwrap().insert(key.clone(), flight.clone());
    if let Some(started) = started {
        let _ = started.send(flight.clone());
    }
    let bus = wa.bus();
    let mut fetched = transfer(wa, client, chat, id, &message, &partial, size).await;
    if fetched.is_err()
        && asked
        && let Some(moved) = reuploaded(wa, client, chat, id, &message).await
    {
        // gone from the server (it keeps media a few weeks): the phone sent it again
        message = moved;
        if let Err(e) = wa.store.set_raw(chat, id, &codec::message_to_vec(&message)) {
            warn!("keeping where {id} now is: {e}"); // (the fetch goes on: its flight must land)
        }
        fetched = transfer(wa, client, chat, id, &message, &partial, size).await;
    }
    let landed = match fetched {
        Ok(()) => finish(wa, chat, id, &partial, &path, ext.as_str()).await,
        Err(e) => {
            let _ = std::fs::remove_file(&partial);
            Err(anyhow!("couldn't fetch it (the phone may need to send it again): {e}"))
        }
    };
    wa.fetches.lock().unwrap().remove(&key);
    flight.over.send_replace(Some(landed.as_ref().map(Clone::clone).map_err(|e| e.to_string())));
    if let Some(bus) = bus.as_ref() {
        match &landed {
            Ok(_) => {
                bus.checked(chat, id, size).await;
                if let Ok(Some(shown)) = wa.store.message(chat, id) {
                    bus.message(chat, shown).await; // (as it is now it has its file)
                }
            }
            Err(_) => bus.progress(chat, id, 0, 0).await,
        }
    }
    landed
}

/// One download of a message's file into `partial`, checked as it comes where it can be,
/// and told (Progress, Checked) as it goes.
async fn transfer(wa: &Wa, client: &Client, chat: &str, id: &str, message: &wa::Message, partial: &Path, size: u64) -> Result<()> {
    let (part, _, _) = downloadable(message).ok_or_else(|| anyhow!("nothing to fetch"))?;
    let (writer, mut told) = stream::Checked::create(partial, sidecar_of(message))?;
    let bus = wa.bus();
    let download = client.download_to_writer(part, writer, DownloadLimits::default());
    tokio::pin!(download);
    let (mut said, mut when, mut checked, mut checked_when) = (0u64, Instant::now(), 0u64, Instant::now());
    let fetched = loop {
        tokio::select! {
            fetched = &mut download => break fetched,
            heard = told.changed() => {
                if heard.is_err() {
                    break (&mut download).await;
                }
                let got = *told.borrow_and_update();
                let Some(bus) = bus.as_ref() else { continue };
                // what may be played: the first of it at once, then ten times a second at most
                if got.checked > checked && (checked == 0 || checked_when.elapsed() >= Duration::from_millis(100)) {
                    (checked, checked_when) = (got.checked, Instant::now());
                    bus.checked(chat, id, checked).await;
                }
                // a few times a second at most, and only once a percent more has come
                if got.written.saturating_sub(said) * 100 >= size.max(1)
                    && when.elapsed() >= Duration::from_millis(150)
                {
                    (said, when) = (got.written, Instant::now());
                    bus.progress(chat, id, got.written, size).await;
                }
            }
        }
    };
    fetched.map(|_| ()).map_err(|e| anyhow!("{e}"))
}

/// Media the server no longer has, asked of the phone again (it uploads it anew): the
/// message as it now is, pointing at the new copy; None if that didn't work out.
async fn reuploaded(wa: &Wa, client: &Client, chat: &str, id: &str, message: &wa::Message) -> Option<wa::Message> {
    log::info!("{id} isn't on the server as it was: asking the phone to send it again");
    let Some(key) = media_key(message).and_then(|k| <[u8; 32]>::try_from(k).ok()) else {
        warn!("asking the phone for {id} again: it has no media key");
        return None;
    };
    let Some(shown) = wa.store.message(chat, id).ok().flatten() else {
        warn!("asking the phone for {id} again: the message isn't kept");
        return None;
    };
    let Ok(chat_jid) = chat.parse::<Jid>() else {
        warn!("asking the phone for {id} again: bad chat {chat}");
        return None;
    };
    let sender: Option<Jid> = if shown.me { None } else { shown.sender.parse().ok() };
    let target = match MessageId::new(id).map_err(|e| e.to_string()).and_then(|mid| {
        MessageRef::new(&chat_jid, mid, sender.as_ref(), shown.me).map_err(|e| e.to_string())
    }) {
        Ok(target) => target,
        Err(e) => {
            warn!("asking the phone for {id} again: {e}");
            return None;
        }
    };
    let request = MediaReuploadRequest { target, media_key: &key };
    let answer = tokio::time::timeout(Duration::from_secs(40), client.media_reupload().request(&request)).await;
    match answer {
        Ok(Ok(MediaRetryResult::Success { direct_path })) => {
            log::info!("the phone sent {id} again");
            let mut moved = message.clone();
            set_direct_path(&mut moved, direct_path);
            Some(moved)
        }
        Ok(Ok(other)) => {
            warn!("asked the phone for {id} again: {other:?}");
            None
        }
        Ok(Err(e)) => {
            warn!("asked the phone for {id} again: {e}");
            None
        }
        Err(_) => {
            warn!("asked the phone for {id} again: no answer");
            None
        }
    }
}

macro_rules! each_media {
    ($message:expr, $m:ident => $body:expr) => {{
        let base: &mut wa::Message = $message;
        if let Some($m) = base.image_message.as_option_mut() { $body }
        if let Some($m) = base.video_message.as_option_mut() { $body }
        if let Some($m) = base.audio_message.as_option_mut() { $body }
        if let Some($m) = base.document_message.as_option_mut() { $body }
        if let Some($m) = base.sticker_message.as_option_mut() { $body }
    }};
}

fn media_key(message: &wa::Message) -> Option<Vec<u8>> {
    let base = message.get_base_message();
    base.image_message.as_option().and_then(|m| m.media_key.clone())
        .or_else(|| base.video_message.as_option().and_then(|m| m.media_key.clone()))
        .or_else(|| base.audio_message.as_option().and_then(|m| m.media_key.clone()))
        .or_else(|| base.document_message.as_option().and_then(|m| m.media_key.clone()))
        .or_else(|| base.sticker_message.as_option().and_then(|m| m.media_key.clone()))
}

/// Points the message's file at a new copy (its own place on the server), wherever in its
/// wrappers it is (as get_base_message finds it: sent from another device of ours, in a
/// disappearing chat, view-once, a document with a caption, edited).
fn set_direct_path(message: &mut wa::Message, path: String) {
    let base = base_mut(message);
    // (the old full address goes too: a downloader trying it first would fetch the old copy)
    each_media!(&mut *base, m => { m.direct_path = Some(path.clone()); m.url = None; });
}

fn base_mut(message: &mut wa::Message) -> &mut wa::Message {
    macro_rules! into {
        ($current:ident, $field:ident) => {
            if $current.$field.as_option().is_some_and(|w| w.message.as_option().is_some()) {
                $current = $current.$field.as_option_mut().unwrap().message.as_option_mut().unwrap();
            }
        };
    }
    let mut current = message;
    into!(current, device_sent_message);
    into!(current, ephemeral_message);
    into!(current, view_once_message);
    into!(current, view_once_message_v2);
    into!(current, view_once_message_v2_extension);
    into!(current, document_with_caption_message);
    into!(current, edited_message);
    current
}

/// A fetch that came whole: in its place, and a video's first frame made its poster.
async fn finish(wa: &Wa, chat: &str, id: &str, partial: &Path, path: &Path, ext: &str) -> Result<String> {
    std::fs::rename(partial, path)?;
    if ext == "mp4" {
        // its first frame, sharp, for its place in the conversation (the preview that
        // came with it is a blur)
        let (video, poster) = (path.to_path_buf(), poster_path(path));
        let _ = tokio::task::spawn_blocking(move || {
            std::process::Command::new("ffmpeg")
                .args(["-v", "error", "-y", "-i"])
                .arg(&video)
                .args(["-frames:v", "1", "-vf", "scale='min(720,iw)':-2", "-q:v", "4"])
                .arg(&poster)
                .stdin(std::process::Stdio::null())
                .status()
        })
        .await;
    }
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

/// A file from disk as a message to send: a photo or a video as one (with `caption`),
/// anything else as a document under its own name, uploaded. (message, kind, file name)
pub async fn file_message(client: &Client, path: &str, caption: &str) -> Result<(wa::Message, &'static str, String)> {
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
    // what the other side shows before it fetches it: its shape, its length, a preview
    let looked = if matches!(kind, "image" | "video") {
        let at = path.to_string();
        tokio::task::spawn_blocking(move || look_at(&at)).await.unwrap_or_default()
    } else {
        Looked::default()
    };
    let uploaded = client.upload(bytes, media_type, UploadOptions::default()).await.map_err(|e| anyhow!("upload: {e}"))?;
    let message = match kind {
        "image" => {
            let mut options = ImageOptions::default().with_caption(caption).with_mimetype(mime);
            if let Some(preview) = looked.preview.clone() {
                options = options.with_jpeg_thumbnail(preview);
            }
            image_message(uploaded, options)
        }
        "video" => {
            let mut options = VideoOptions::default().with_caption(caption).with_mimetype(mime);
            if let Some(preview) = looked.preview.clone() {
                options = options.with_jpeg_thumbnail(preview);
            }
            if looked.seconds > 0 {
                options = options.with_duration_seconds(looked.seconds);
            }
            video_message(uploaded, options)
        }
        "audio" => audio_message(uploaded, AudioOptions::default().with_mimetype(mime)),
        _ => document_message(
            uploaded,
            DocumentOptions::default().with_file_name(name.as_str()).with_title(name.as_str()).with_caption(caption).with_mimetype(mime),
        ),
    };
    let mut message = message;
    if let Some(image) = message.image_message.as_option_mut()
        && looked.width > 0
    {
        (image.width, image.height) = (Some(looked.width), Some(looked.height));
    }
    if let Some(video) = message.video_message.as_option_mut()
        && looked.width > 0
    {
        (video.width, video.height) = (Some(looked.width), Some(looked.height));
    }
    // whatsapp-rust builds a video's "streaming sidecar" (the checks for playing it as it
    // comes) with its windows laid out unlike WhatsApp's own (stream.rs): one that doesn't
    // check out could stop the other side playing it. Without one, it is fetched whole
    // first, as many are.
    if let Some(video) = message.video_message.as_option_mut() {
        video.streaming_sidecar = None;
    }
    if let Some(audio) = message.audio_message.as_option_mut() {
        audio.streaming_sidecar = None;
    }
    Ok((message, kind, name))
}

/// Sends a file from disk: a photo or a video as one (with `caption`), anything else as a
/// document under its own name. Returns the new message's id.
pub async fn send_file(wa: &Wa, chat: &str, path: &str, caption: &str) -> Result<String> {
    let to: Jid = chat.parse().map_err(|e| anyhow!("bad chat id {chat}: {e}"))?;
    let client = wa.client()?;
    let (mut message, kind, name) = file_message(client, path, caption).await?;
    super::mentions::mark(client, &to, &mut message, caption).await;
    let sent = super::send_in(wa, client, chat, to, message.clone()).await?;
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
