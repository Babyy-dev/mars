use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime};

use md5::{Digest, Md5};
use serde_json::{Value, json};
use tokio::process::Command;

use super::mime::{Kind, MimeDb};
use crate::mailbox::CmdError;
use crate::util::{file_uri, http, random_hex, xdg};

const RENDERER: &str = "pdftoppm";
const LONGEST_SIDE_PX: &str = "1024";
const RENDER_LIMIT: Duration = Duration::from_secs(10);
const KEPT_FOR: Duration = Duration::from_hours(24 * 30);

fn pages_dir() -> PathBuf {
    xdg::cache().join("mars/files/pages")
}

fn failed(error: &impl ToString) -> CmdError {
    CmdError::new("failed", error.to_string())
}

pub(super) async fn first_page(pdf: &Path, mime: &MimeDb) -> Result<Value, CmdError> {
    let name = pdf
        .file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_default();
    if mime.kind(mime.by_name(&name)) != Kind::Pdf {
        return Err(CmdError::bad_request("only a PDF has pages".into()));
    }
    let modified = fs::metadata(pdf)
        .and_then(|meta| meta.modified())
        .map_err(|error| failed(&error))?;
    let digest = Md5::digest(file_uri::uri_of_path(pdf).as_bytes());
    let picture = pages_dir().join(format!("{}.png", http::hex(&digest)));
    if !made_since(&picture, modified) {
        render(pdf, &picture).await?;
        forget_pages_older_than(KEPT_FOR);
    }
    Ok(json!({"picture": picture}))
}

fn made_since(picture: &Path, modified: SystemTime) -> bool {
    fs::metadata(picture)
        .and_then(|meta| meta.modified())
        .is_ok_and(|made| made >= modified)
}

async fn render(pdf: &Path, picture: &Path) -> Result<(), CmdError> {
    fs::create_dir_all(pages_dir()).map_err(|error| failed(&error))?;
    let part = pages_dir().join(format!("{}.part", random_hex()));
    let rendering = Command::new(RENDERER)
        .args([
            "-png",
            "-singlefile",
            "-f",
            "1",
            "-l",
            "1",
            "-scale-to",
            LONGEST_SIDE_PX,
        ])
        .arg(pdf)
        .arg(&part)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .status();
    let status = tokio::time::timeout(RENDER_LIMIT, rendering)
        .await
        .map_err(|_| failed(&format!("{RENDERER} took longer than {RENDER_LIMIT:?}")))?
        .map_err(|error| failed(&error))?;
    let rendered = part.with_extension("part.png");
    if !status.success() {
        if let Err(error) = fs::remove_file(&rendered) {
            log::debug!("{}: {error}", rendered.display());
        }
        return Err(failed(&format!("{RENDERER}: {status}")));
    }
    fs::rename(&rendered, picture).map_err(|error| failed(&error))
}

fn forget_pages_older_than(age: Duration) {
    let Ok(pages) = fs::read_dir(pages_dir()) else {
        return;
    };
    let Some(cutoff) = SystemTime::now().checked_sub(age) else {
        return;
    };
    for page in pages.flatten() {
        let old = page
            .metadata()
            .and_then(|meta| meta.modified())
            .is_ok_and(|made| made < cutoff);
        if old && let Err(error) = fs::remove_file(page.path()) {
            log::info!("{}: {error}", page.path().display());
        }
    }
}
