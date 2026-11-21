use std::path::Path;

const MOST_NAME_BYTES: usize = 200;
const FALLBACK_NAME: &str = "file";
const UNKNOWN_MIME: &str = "application/octet-stream";

const MIME_TYPES: &[(&str, &str)] = &[
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("png", "image/png"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("heic", "image/heic"),
    ("heif", "image/heif"),
    ("avif", "image/avif"),
    ("bmp", "image/bmp"),
    ("svg", "image/svg+xml"),
    ("mp4", "video/mp4"),
    ("m4v", "video/mp4"),
    ("mov", "video/quicktime"),
    ("mkv", "video/x-matroska"),
    ("webm", "video/webm"),
    ("avi", "video/x-msvideo"),
    ("3gp", "video/3gpp"),
    ("mp3", "audio/mpeg"),
    ("m4a", "audio/mp4"),
    ("flac", "audio/flac"),
    ("ogg", "audio/ogg"),
    ("opus", "audio/opus"),
    ("wav", "audio/wav"),
    ("pdf", "application/pdf"),
    ("txt", "text/plain"),
    ("md", "text/markdown"),
    ("html", "text/html"),
    ("csv", "text/csv"),
    ("json", "application/json"),
    ("zip", "application/zip"),
    ("tar", "application/x-tar"),
    ("gz", "application/gzip"),
    ("7z", "application/x-7z-compressed"),
    ("apk", "application/vnd.android.package-archive"),
    ("doc", "application/msword"),
    (
        "docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    ),
    (
        "xlsx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    ),
    (
        "pptx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    ),
    ("odt", "application/vnd.oasis.opendocument.text"),
    ("ics", "text/calendar"),
    ("vcf", "text/vcard"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileKind {
    Photo,
    Video,
    Other,
}

impl FileKind {
    #[must_use]
    pub fn of_mime(mime: &str) -> Self {
        if mime.starts_with("image/") {
            Self::Photo
        } else if mime.starts_with("video/") {
            Self::Video
        } else {
            Self::Other
        }
    }

    #[must_use]
    pub fn shared<'a>(mimes: impl IntoIterator<Item = &'a str>) -> Self {
        let mut kinds = mimes.into_iter().map(Self::of_mime);
        let Some(first) = kinds.next() else {
            return Self::Other;
        };
        if kinds.all(|kind| kind == first) {
            first
        } else {
            Self::Other
        }
    }
}

#[must_use]
pub fn mime_for(name: &str) -> &'static str {
    let Some(extension) = Path::new(name).extension().and_then(|it| it.to_str()) else {
        return UNKNOWN_MIME;
    };
    MIME_TYPES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(extension))
        .map_or(UNKNOWN_MIME, |(_, mime)| mime)
}

#[must_use]
pub fn safe_name(offered: &str) -> String {
    let cleaned: String = offered
        .chars()
        .map(|it| {
            if it == '/' || it == '\\' || it.is_control() {
                '_'
            } else {
                it
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() || trimmed.chars().all(|it| it == '.') {
        return FALLBACK_NAME.to_owned();
    }
    shortened(trimmed)
}

fn shortened(name: &str) -> String {
    if name.len() <= MOST_NAME_BYTES {
        return name.to_owned();
    }
    let extension = Path::new(name)
        .extension()
        .and_then(|it| it.to_str())
        .filter(|it| it.len() < MOST_NAME_BYTES / 4)
        .map(|it| format!(".{it}"))
        .unwrap_or_default();
    let mut stem_end = MOST_NAME_BYTES - extension.len();
    while !name.is_char_boundary(stem_end) {
        stem_end -= 1;
    }
    format!("{}{extension}", &name[..stem_end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_never_leave_the_folder() {
        assert_eq!(safe_name("../../etc/passwd"), ".._.._etc_passwd");
        assert_eq!(safe_name(".."), "file");
        assert_eq!(safe_name("  "), "file");
        assert_eq!(safe_name("a\0b\nc"), "a_b_c");
        assert_eq!(safe_name("boarding-pass.pdf"), "boarding-pass.pdf");
    }

    #[test]
    fn long_names_keep_their_extension() {
        let long = format!("{}.jpeg", "é".repeat(150));
        let short = safe_name(&long);
        assert!(short.len() <= MOST_NAME_BYTES);
        assert_eq!(
            Path::new(&short).extension().and_then(|it| it.to_str()),
            Some("jpeg")
        );
    }

    #[test]
    fn kinds_follow_the_mime_types() {
        assert_eq!(mime_for("IMG_1.JPG"), "image/jpeg");
        assert_eq!(mime_for("noextension"), UNKNOWN_MIME);
        assert_eq!(
            FileKind::shared(["image/jpeg", "image/png"]),
            FileKind::Photo
        );
        assert_eq!(
            FileKind::shared(["image/jpeg", "video/mp4"]),
            FileKind::Other
        );
    }
}
