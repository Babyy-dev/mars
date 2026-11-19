use std::path::Path;
use std::process::Stdio;

use tokio::io::AsyncReadExt;
use tokio::process::Command;

use super::install_error::InstallError;

const SFNT_MAGICS: [[u8; 4]; 3] = [[0x00, 0x01, 0x00, 0x00], *b"OTTO", *b"true"];
const FC_SCAN: &str = "fc-scan";
const FC_CACHE: &str = "fc-cache";
const RESCAN_EVEN_IF_CACHED: &str = "--force";
const FIRST_FAMILY_PER_FACE: &str = "%{family[0]}\n";

async fn has_sfnt_header(file: &Path) -> bool {
    let mut header = [0_u8; 4];
    let Ok(mut opened) = tokio::fs::File::open(file).await else {
        return false;
    };
    opened.read_exact(&mut header).await.is_ok() && SFNT_MAGICS.contains(&header)
}

pub(super) async fn font_family(file: &Path) -> Option<String> {
    if !has_sfnt_header(file).await {
        return None;
    }
    let scanned = Command::new(FC_SCAN)
        .arg("--format")
        .arg(FIRST_FAMILY_PER_FACE)
        .arg(file)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .ok()?;
    if !scanned.status.success() {
        return None;
    }
    String::from_utf8_lossy(&scanned.stdout)
        .lines()
        .map(str::trim)
        .find(|family| !family.is_empty())
        .map(String::from)
}

pub(super) async fn cache_refreshed(folder: &Path) -> Result<(), InstallError> {
    let refreshed = Command::new(FC_CACHE)
        .arg(RESCAN_EVEN_IF_CACHED)
        .arg(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(InstallError::CacheNotStarted)?;
    if refreshed.status.success() {
        return Ok(());
    }
    Err(InstallError::Cache {
        folder: folder.to_path_buf(),
        said: String::from_utf8_lossy(&refreshed.stderr)
            .trim()
            .to_string(),
    })
}
