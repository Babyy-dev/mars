use std::env;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use thiserror::Error;
use tokio::fs;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use super::base64;
use super::picture::{Picture, PictureError, whole};
use super::resample::Filter;
use crate::options;

const SEARCH_URL: &str = "https://www.google.com/search?q=";
const SEARCH_MOST_CHARS: usize = 500;
const HEX_DIGITS: &[u8; 16] = b"0123456789ABCDEF";
const IMAGE_SEARCH_UPLOAD: &str = "https://lens.google.com/v3/upload";
const IMAGE_SEARCH_LARGEST_SIDE: usize = 2000;
const SAVE_FOLDER: &str = "Pictures/screenshots";
const GIVE_UP_AFTER: Duration = Duration::from_secs(20);

#[derive(Debug, Error)]
pub(super) enum ActError {
    #[error("{program}: {source}")]
    Run {
        program: &'static str,
        source: io::Error,
    },
    #[error("{0} failed")]
    Failed(&'static str),
    #[error("{0}")]
    Picture(#[from] PictureError),
    #[error("writing {path}: {source}")]
    Write { path: String, source: io::Error },
}

async fn wl_copy(mime: &str, bytes: Vec<u8>) -> Result<(), ActError> {
    let run = |source| ActError::Run {
        program: "wl-copy",
        source,
    };
    let mut child = Command::new("wl-copy")
        .args(["--type", mime])
        .env_remove("LD_PRELOAD")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(run)?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(&bytes).await.map_err(run)?;
    }
    let status = tokio::time::timeout(GIVE_UP_AFTER, child.wait())
        .await
        .map_err(|_| ActError::Failed("wl-copy"))?
        .map_err(run)?;
    if status.success() {
        Ok(())
    } else {
        Err(ActError::Failed("wl-copy"))
    }
}

pub(super) async fn copy_text(text: &str) -> Result<(), ActError> {
    wl_copy("text/plain;charset=utf-8", text.as_bytes().to_vec()).await
}

pub(super) async fn copy_image(picture: Picture) -> Result<(), ActError> {
    let png = blocking(move || picture.to_png()).await?;
    wl_copy("image/png", png).await
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, PictureError> + Send + 'static,
) -> Result<T, ActError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| ActError::Run {
            program: "lens",
            source: io::Error::other(e),
        })?
        .map_err(ActError::from)
}

fn home() -> PathBuf {
    env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

pub(super) fn tilde(path: &Path) -> String {
    let home = home();
    match path.strip_prefix(&home) {
        Ok(rest) if !home.as_os_str().is_empty() => format!("~/{}", rest.display()),
        _ => path.display().to_string(),
    }
}

pub(super) async fn save(picture: Picture) -> Result<PathBuf, ActError> {
    let folder = home().join(env::var("HYPRSHOT_DIR").unwrap_or_else(|_| SAVE_FOLDER.into()));
    let stamp = jiff::Zoned::now().strftime("%Y-%m-%d-%H%M%S").to_string();
    let path = folder.join(format!("lens-{stamp}.png"));
    let written = |source| ActError::Write {
        path: tilde(&path),
        source,
    };
    fs::create_dir_all(&folder).await.map_err(written)?;
    let png = blocking(move || picture.to_png()).await?;
    fs::write(&path, png).await.map_err(written)?;
    Ok(path)
}

fn quoted(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b' ' => out.push('+'),
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' => {
                out.push(char::from(byte));
            }
            _ => {
                out.push('%');
                out.push(char::from(HEX_DIGITS[usize::from(byte >> 4)]));
                out.push(char::from(HEX_DIGITS[usize::from(byte & 0x0f)]));
            }
        }
    }
    out
}

#[must_use]
pub(super) fn search_url(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let line: String = words.join(" ").chars().take(SEARCH_MOST_CHARS).collect();
    format!("{SEARCH_URL}{}", quoted(&line))
}

fn upload_page(png: &[u8], action: &str) -> String {
    let data = base64::encode(png);
    format!(
        "<!doctype html><meta charset=\"utf-8\"><title>Google Lens</title>
<body style=\"background:#111;color:#aaa;font:14px sans-serif\">uploading to Google Lens…
<form id=\"f\" method=\"POST\" enctype=\"multipart/form-data\" action=\"{action}\">
<input type=\"file\" name=\"encoded_image\" id=\"i\" hidden></form>
<script>
const bin = atob(\"{data}\");
const bytes = new Uint8Array(bin.length);
for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
const dt = new DataTransfer();
dt.items.add(new File([bytes], \"image.png\", {{type: \"image/png\"}}));
document.getElementById(\"i\").files = dt.files;
document.getElementById(\"f\").submit();
</script>
"
    )
}

fn fitted_for_upload(picture: Picture) -> Picture {
    let largest = picture.width.max(picture.height);
    if largest <= IMAGE_SEARCH_LARGEST_SIDE {
        return picture;
    }
    let fit = |side: usize| {
        whole(((side * IMAGE_SEARCH_LARGEST_SIDE) as f64 / largest as f64).round()).max(1)
    };
    picture.resized(fit(picture.width), fit(picture.height), Filter::Bicubic)
}

pub(super) async fn image_search_page(picture: Picture) -> Result<String, ActError> {
    let png = blocking(move || fitted_for_upload(picture).to_png()).await?;
    let folder = options::user_dir("XDG_CACHE_HOME")
        .map_or_else(|| home().join(".cache"), PathBuf::from)
        .join("mars-lens");
    let path = folder.join("lens-upload.html");
    let written = |source| ActError::Write {
        path: tilde(&path),
        source,
    };
    let action = format!(
        "{IMAGE_SEARCH_UPLOAD}?hl=en&st={}",
        jiff::Timestamp::now().as_millisecond()
    );
    fs::create_dir_all(&folder).await.map_err(written)?;
    fs::write(&path, upload_page(&png, &action))
        .await
        .map_err(written)?;
    Ok(format!("file://{}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_quotes_like_a_form() {
        assert_eq!(
            search_url("  what is\n a  café?&x "),
            "https://www.google.com/search?q=what+is+a+caf%C3%A9%3F%26x"
        );
    }
}
