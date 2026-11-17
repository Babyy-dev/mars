use std::io;
use std::path::Path;
use std::process::Stdio;

use thiserror::Error;
use tokio::process::Command;

const CURL: &str = "curl";
const CURL_ARGS: [&str; 10] = [
    "-fsSL",
    "--proto",
    "=https",
    "--proto-redir",
    "=https",
    "--connect-timeout",
    "8",
    "--max-time",
    "120",
    "-A",
];
const USER_AGENT: &str = "mars-shell/1.0";
const TOO_LARGE: i32 = 63;
const COULD_NOT_CONNECT: [i32; 3] = [6, 7, 28];

#[derive(Debug, Error)]
pub(crate) enum DownloadError {
    #[error("{CURL}: {0}")]
    NotStarted(io::Error),
    #[error("over {0} bytes")]
    TooLarge(u64),
    #[error("offline")]
    Offline,
    #[error("the download failed")]
    Failed,
}

pub(crate) async fn downloaded(
    url: &str,
    into: &Path,
    max_bytes: u64,
) -> Result<(), DownloadError> {
    let output = Command::new(CURL)
        .args(CURL_ARGS)
        .arg(USER_AGENT)
        .arg("--max-filesize")
        .arg(max_bytes.to_string())
        .arg("-o")
        .arg(into)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(DownloadError::NotStarted)?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    log::info!("{CURL} {url}: {}", said.trim());
    Err(match output.status.code() {
        Some(TOO_LARGE) => DownloadError::TooLarge(max_bytes),
        Some(code) if COULD_NOT_CONNECT.contains(&code) => DownloadError::Offline,
        _ => DownloadError::Failed,
    })
}
