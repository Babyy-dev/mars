use std::sync::LazyLock;

use regex::Regex;

use super::unicode;
use crate::util::py;

const NOISE: &str = r"official|video|audio|lyrics?|lyrical|letra|visuali[sz]er|m/?v|hd|4k|hq|remaster(?:ed)?|colou?r coded|explicit|clean";
const SUBTITLE_SEPARATOR: &str = " · ";

static NOISE_BRACKET: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"(?i)\s*[(\[][^)\]]*\b(?:{NOISE})\b[^)\]]*[)\]]")));
static UPLOAD_KIND: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"(?i)\s+-\s+(?:lyrical|lyrics?(?:\s+video)?|full\s+(?:version|song|video|audio)|(?:official\s+)?(?:lyric(?:al)?\s+)?(?:video|audio)\s+song|title\s+track|from\s+["“'])\b.*$"#,
    )
});
static UPLOAD_LEAD: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)^(?:official\s+)?(?:lyrical|lyrics?|full|video|audio)(?:\s+(?:video|song|audio))?\s*[:|\-–]\s+",
    )
});
static UPLOAD_TAIL: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)\s+(?:(?:full|video|audio|title|lyrical)\s+)?song$"));
static PARTS_SPLIT: LazyLock<Regex> = LazyLock::new(|| pattern(r"\s+[|｜]\s+"));
static SHOW_PART: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)^(?:season|series|episode|ep\.?)\s*\d+$"));
static SINGERS_SPLIT: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)\s+(?:x|y|&|and|feat\.?|ft\.?)\s+|\s*,\s*"));
static LIST_NUMBER: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^\s*(?:#\s*\d+\s*[.):\-–]?|\d+\s*[.):]|\d+\s+[\-–])\s+"));
static CHANNEL_NAME_TAIL: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)(?:vevo|tv|official|\s+-\s+topic)$"));
static VERSION_TAIL: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?i)\s+-\s+[^-]*\b(?:remaster(?:ed)?|version|edit|mix|live|mono)\b.*$")
});
static CHANNEL_TAIL: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)(?:vevo|\s+-\s+topic|\s+official)$"));
static CHANNEL_TAIL_SHOWN: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)(?:vevo|\s+-\s+topic)$"));
static FEAT_TAIL: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)\s*[(\[]?\b(?:ft|feat)\b\.?\s.*$"));
static YOUTUBE_ID: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[\p{L}\p{N}_-]{6,20}$"));
static UNREAD_COUNT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\(\d+\+?\)\s+"));

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("a valid pattern")
}

#[must_use]
fn strip_chars<'a>(s: &'a str, chars: &str) -> &'a str {
    s.trim_matches(|c| chars.contains(c))
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Url {
    pub scheme: String,
    pub host: String,
    pub path: String,
    pub query: String,
}

fn scheme_of(url: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = url.split_once(':')?;
    let valid = scheme
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    valid.then_some((scheme, rest))
}

fn without_last_params(path: &str) -> &str {
    match path.rfind('/') {
        Some(slash) => match path[slash..].find(';') {
            Some(semicolon) => &path[..slash + semicolon],
            None => path,
        },
        None => path.split(';').next().unwrap_or(""),
    }
}

fn host_of(netloc: &str) -> &str {
    let host = netloc.rsplit('@').next().unwrap_or("");
    match host.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => host.split(':').next().unwrap_or(""),
    }
}

#[must_use]
pub(super) fn urlparse(url: &str) -> Url {
    let (scheme, rest) = scheme_of(url).unwrap_or(("", url));
    let rest = rest.split('#').next().unwrap_or("");
    let (netloc, after) = match rest.strip_prefix("//") {
        Some(r) => r.split_at(r.find(['/', '?']).unwrap_or(r.len())),
        None => ("", rest),
    };
    let (path, query) = after.split_once('?').unwrap_or((after, ""));
    Url {
        scheme: scheme.to_ascii_lowercase(),
        host: host_of(netloc).to_lowercase(),
        path: without_last_params(path).to_string(),
        query: query.to_string(),
    }
}

fn hex_byte(high: u8, low: u8) -> Option<u8> {
    let high = char::from(high).to_digit(16)?;
    let low = char::from(low).to_digit(16)?;
    u8::try_from(high * 16 + low).ok()
}

#[must_use]
pub(super) fn unquote(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Some(byte) = hex_byte(bytes[i + 1], bytes[i + 2])
        {
            out.push(byte);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn query_value(query: &str, key: &str) -> Option<String> {
    let decode = |s: &str| unquote(&s.replace('+', " "));
    query
        .split('&')
        .filter_map(|part| part.split_once('='))
        .find(|(k, v)| decode(k) == key && !v.is_empty())
        .map(|(_, v)| decode(v))
}

#[must_use]
pub(super) fn youtube_id(url: &str) -> String {
    let url = urlparse(url);
    let video = if url.host == "youtu.be" {
        strip_chars(&url.path, "/").to_string()
    } else if url.host.ends_with("youtube.com") {
        query_value(&url.query, "v").unwrap_or_default()
    } else {
        return String::new();
    };
    if YOUTUBE_ID.is_match(&video) {
        video
    } else {
        String::new()
    }
}

#[must_use]
pub(super) fn youtube_thumb(url: &str) -> String {
    let video = youtube_id(url);
    if video.is_empty() {
        String::new()
    } else {
        format!("https://i.ytimg.com/vi/{video}/maxresdefault.jpg")
    }
}

#[must_use]
pub(super) fn url_file_name(url: &str) -> String {
    let path = urlparse(url).path;
    let name = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    unquote(if name == "." { "" } else { name })
}

#[must_use]
pub(super) fn clean_title(title: &str) -> String {
    let title = NOISE_BRACKET.replace_all(title, "");
    let title = UPLOAD_KIND.replace_all(&title, "");
    let title = UPLOAD_LEAD.replace_all(py::strip(&title), "");
    py::strip(&UPLOAD_TAIL.replace_all(&title, "")).to_string()
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct TitleParts {
    pub parts: Vec<String>,
    pub show_dropped: bool,
}

#[must_use]
pub(super) fn title_parts(title: &str, channel: &str) -> TitleParts {
    let parts: Vec<String> = PARTS_SPLIT.split(title).map(String::from).collect();
    if parts.len() > 2 {
        let channel = py::strip(channel).to_lowercase();
        let song: Vec<String> = parts
            .iter()
            .filter(|part| {
                let part = py::strip(part);
                let names_channel = !channel.is_empty() && channel.contains(&part.to_lowercase());
                !SHOW_PART.is_match(part) && !names_channel
            })
            .cloned()
            .collect();
        if 2 <= song.len() && song.len() < parts.len() {
            return TitleParts {
                parts: song,
                show_dropped: true,
            };
        }
    }
    TitleParts {
        parts,
        show_dropped: false,
    }
}

pub(super) struct Names<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    pub url: &'a str,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct SongQuery {
    pub artist: String,
    pub title: String,
}

fn channel_names_second(channel: &str, first: &str, second: &str) -> bool {
    let channel = folded(&CHANNEL_NAME_TAIL.replace(py::strip(channel), ""));
    !channel.is_empty() && folded(second).contains(&channel) && !folded(first).contains(&channel)
}

#[must_use]
pub(super) fn lyrics_query(names: &Names) -> SongQuery {
    let youtube = !youtube_thumb(names.url).is_empty();
    let TitleParts {
        parts,
        show_dropped,
    } = title_parts(names.title, names.artist);
    let mut artist = if show_dropped {
        SINGERS_SPLIT
            .split(&parts[1])
            .next()
            .unwrap_or("")
            .to_string()
    } else {
        names.artist.to_string()
    };
    let mut title = if youtube {
        clean_title(&parts[0])
    } else {
        NOISE_BRACKET.replace_all(&parts[0], "").into_owned()
    };
    if youtube {
        title = LIST_NUMBER.replace(&title, "").into_owned();
        if let Some((first, second)) = title.split_once(" - ") {
            let (by, song) = if channel_names_second(names.artist, first, second) {
                (second, first)
            } else {
                (first, second)
            };
            (artist, title) = (by.to_string(), song.to_string());
        }
    } else {
        title = VERSION_TAIL.replace_all(&title, "").into_owned();
    }
    let artist = CHANNEL_TAIL.replace_all(py::strip(&artist), "");
    let title = FEAT_TAIL.replace_all(&title, "");
    SongQuery {
        artist: strip_chars(&artist, " ,").to_string(),
        title: strip_chars(&title, " -").to_string(),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct ShownNames {
    pub title: String,
    pub subtitle: String,
}

#[must_use]
pub(super) fn display_names(names: &Names) -> ShownNames {
    let mut title = names.title.to_string();
    let mut artist = names.artist.to_string();
    if !youtube_thumb(names.url).is_empty() {
        let parts = title_parts(&title, &artist).parts;
        title = clean_title(&parts[0]);
        if parts.len() > 1 {
            artist = parts[1..].join(SUBTITLE_SEPARATOR);
        } else if let Some((by, song)) = title.split_once(" - ") {
            (artist, title) = (by.to_string(), song.to_string());
        }
        artist = CHANNEL_TAIL_SHOWN
            .replace_all(py::strip(&artist), "")
            .into_owned();
    }
    let subtitle: Vec<&str> = [py::strip(&artist), py::strip(names.album)]
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect();
    let shown = strip_chars(&title, " -");
    ShownNames {
        title: if shown.is_empty() {
            names.title.to_string()
        } else {
            shown.to_string()
        },
        subtitle: subtitle.join(SUBTITLE_SEPARATOR),
    }
}

#[must_use]
pub(super) fn bar_label(names: &Names) -> String {
    let shown = display_names(names);
    let who = shown
        .subtitle
        .split(SUBTITLE_SEPARATOR)
        .next()
        .unwrap_or("");
    if who.is_empty() {
        shown.title
    } else {
        format!("{}{SUBTITLE_SEPARATOR}{who}", shown.title)
    }
}

#[must_use]
pub(super) fn folded(text: &str) -> String {
    unicode::casefold(text)
        .chars()
        .filter(|c| unicode::alnum(*c))
        .collect()
}

#[must_use]
pub(super) fn same_source(stream_name: &str, title: &str) -> bool {
    let (stream, title) = (folded(stream_name), folded(title));
    !stream.is_empty() && !title.is_empty() && (stream.contains(&title) || title.contains(&stream))
}

#[must_use]
pub(super) fn stream_title(name: &str, suffix: &str) -> String {
    let mut name = name;
    if !suffix.is_empty() && name.ends_with(suffix) && name.chars().count() > suffix.chars().count()
    {
        name = &name[..name.len() - suffix.len()];
    }
    py::strip(&UNREAD_COUNT.replace(name, "")).to_string()
}

#[must_use]
pub(super) fn wrapping(stream_name: &str, title: &str) -> String {
    if title.is_empty() {
        return String::new();
    }
    stream_name.find(title).map_or(String::new(), |at| {
        stream_name[at + title.len()..].to_string()
    })
}

#[must_use]
pub(super) fn clip(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let head: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{}…", head.trim_end_matches(py::space))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(title: &str, channel: &str) -> SongQuery {
        lyrics_query(&Names {
            title,
            artist: channel,
            album: "",
            url: "https://www.youtube.com/watch?v=abcdefghijk",
        })
    }

    #[test]
    fn numbered_swapped_and_joined_by_y() {
        let got = query(
            "21. El Perdón - Nicky Jam y Enrique Iglesias  (Official Music Video YTMAs)",
            "NickyJamTV",
        );
        assert_eq!(got.artist, "Nicky Jam y Enrique Iglesias");
        assert_eq!(got.title, "El Perdón");
        assert_eq!(SINGERS_SPLIT.split(&got.artist).next(), Some("Nicky Jam"));
    }

    #[test]
    fn list_numbers_are_dropped() {
        for title in ["07 - Dancing", "#3 Dancing", "7. Dancing"] {
            let got = query(&format!("{title} - Band"), "BandVEVO");
            assert_eq!(got.title, "Dancing", "{title}");
        }
    }

    #[test]
    fn artist_first_titles_keep_their_order() {
        let got = query("Artist - Dancing (Official Video)", "ArtistVEVO");
        assert_eq!(got.artist, "Artist");
        assert_eq!(got.title, "Dancing");
    }
}
