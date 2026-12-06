use super::super::bubble;
use super::super::look::text;
use super::Msg;

pub(in super::super) struct Words {
    pub shown: String,
    pub as_sent: String,
    pub mentions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in super::super) enum Outgoing {
    Text { preview: bool },
    Reply { in_chat: bool },
    File { path: String },
    ReplyFile { path: String, in_chat: bool },
    Mail { everyone: bool, files: Vec<String> },
}

pub(in super::super) struct Unsent {
    pub words: Words,
    pub reply: String,
    pub outgoing: Outgoing,
}

pub(in super::super) fn file_kind(path: &str) -> &'static str {
    let extension = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match extension.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "heic" | "heif" | "bmp" | "avif" => "image",
        "mp4" | "mov" | "webm" | "mkv" | "m4v" | "3gp" => "video",
        "mp3" | "ogg" | "opus" | "m4a" | "wav" | "flac" | "aac" => "audio",
        _ => "document",
    }
}

fn basename(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn file_label(path: &str) -> &str {
    match file_kind(path) {
        "image" => "Photo",
        "video" => "Video",
        "audio" => "Audio",
        _ => basename(path),
    }
}

pub(super) fn expecting_file(mine: &mut Msg, path: &str) {
    let kind = file_kind(path);
    let caption = bubble::labelled(file_label(path), text(mine, "text"));
    mine.insert("kind".into(), kind.into());
    mine.insert("media".into(), path.into());
    mine.insert("text".into(), caption.into());
    if kind == "document" {
        mine.insert("title".into(), basename(path).into());
    }
}
