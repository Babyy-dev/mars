use std::ffi::OsString;
use std::fs::File;
use std::io::Read;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

const MAX_ART_BYTES: u64 = 4 * 1024 * 1024;
const FILE_SCHEME: &str = "file://";
const LOCAL_HOST: &str = "localhost";
const WEB_SCHEMES: &[&str] = &["http://", "https://"];
const IMAGE_SIGNATURES: &[&[u8]] = &[b"\x89PNG\r\n\x1a\n", b"\xff\xd8\xff", b"GIF87a", b"GIF89a"];
const WEBP_CONTAINER: &[u8] = b"RIFF";
const WEBP_KIND: &[u8] = b"WEBP";
const WEBP_KIND_OFFSET: usize = 8;
const HEX_RADIX: u32 = 16;

pub(super) fn advertised(art_url: &str) -> String {
    if WEB_SCHEMES.iter().any(|scheme| art_url.starts_with(scheme)) {
        return art_url.to_owned();
    }
    let Some(path) = local_path(art_url) else {
        return String::new();
    };
    match std::fs::metadata(&path) {
        Ok(found) if found.is_file() && found.len() <= MAX_ART_BYTES => {
            format!(
                "{}#{}.{}-{}",
                without_fragment(art_url),
                found.mtime(),
                found.mtime_nsec(),
                found.len()
            )
        }
        _ => String::new(),
    }
}

pub(super) fn encoded(advertised: &str) -> Option<String> {
    let path = local_path(advertised)?;
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(MAX_ART_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    let small = u64::try_from(bytes.len()).is_ok_and(|length| length <= MAX_ART_BYTES);
    (small && is_image(&bytes)).then(|| STANDARD.encode(&bytes))
}

fn is_image(bytes: &[u8]) -> bool {
    IMAGE_SIGNATURES
        .iter()
        .any(|signature| bytes.starts_with(signature))
        || (bytes.starts_with(WEBP_CONTAINER)
            && bytes
                .get(WEBP_KIND_OFFSET..WEBP_KIND_OFFSET + WEBP_KIND.len())
                .is_some_and(|kind| kind == WEBP_KIND))
}

fn without_fragment(url: &str) -> &str {
    url.split_once('#').map_or(url, |(before, _)| before)
}

fn local_path(url: &str) -> Option<PathBuf> {
    let rest = without_fragment(url).strip_prefix(FILE_SCHEME)?;
    let rest = rest.strip_prefix(LOCAL_HOST).unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    Some(PathBuf::from(OsString::from_vec(percent_decoded(rest)?)))
}

fn percent_decoded(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        if byte == b'%' {
            let digits = std::str::from_utf8(bytes.get(index + 1..index + 3)?).ok()?;
            decoded.push(u8::from_str_radix(digits, HEX_RADIX).ok()?);
            index += 3;
        } else {
            decoded.push(byte);
            index += 1;
        }
    }
    Some(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_art_passes_through_and_unknown_schemes_are_dropped() {
        assert_eq!(
            advertised("https://i.scdn.co/image/ab67"),
            "https://i.scdn.co/image/ab67"
        );
        assert_eq!(advertised("data:image/png;base64,AAAA"), "");
        assert_eq!(advertised("file:///nowhere/art.png"), "");
    }

    #[test]
    fn local_art_is_fingerprinted_and_only_images_are_read() {
        let folder = std::env::temp_dir().join(format!("mars-link-art-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let image = folder.join("cover art.png");
        std::fs::write(&image, b"\x89PNG\r\n\x1a\nrest").unwrap();
        let text = folder.join("secret.txt");
        std::fs::write(&text, b"not a picture").unwrap();

        let url = format!("file://{}", image.display()).replace(' ', "%20");
        let shown = advertised(&url);
        assert!(shown.starts_with(&format!("{url}#")));
        assert_eq!(
            encoded(&shown),
            Some(STANDARD.encode(b"\x89PNG\r\n\x1a\nrest"))
        );
        let text_url = format!("file://{}", text.display());
        assert!(!advertised(&text_url).is_empty());
        assert_eq!(encoded(&advertised(&text_url)), None);

        std::fs::remove_dir_all(&folder).unwrap();
    }
}
