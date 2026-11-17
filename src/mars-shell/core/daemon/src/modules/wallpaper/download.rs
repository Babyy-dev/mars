use std::path::Path;
use std::process::Stdio;

use tokio::process::Command;

use crate::mailbox::CmdError;

pub(super) const MAX_PICTURE_BYTES: u64 = 40 * 1024 * 1024;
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

pub(super) async fn downloaded(url: &str, into: &Path) -> Result<(), CmdError> {
    let output = Command::new(CURL)
        .args(CURL_ARGS)
        .arg(USER_AGENT)
        .arg("--max-filesize")
        .arg(MAX_PICTURE_BYTES.to_string())
        .arg("-o")
        .arg(into)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|error| CmdError::new("failed", format!("{CURL}: {error}")))?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    log::info!("{CURL} {url}: {}", said.trim());
    Err(match output.status.code() {
        Some(TOO_LARGE) => CmdError::new("failed", "The picture is over 40 MB".into()),
        Some(code) if COULD_NOT_CONNECT.contains(&code) => CmdError::unavailable("Offline".into()),
        _ => CmdError::new("failed", "Couldn't download the picture".into()),
    })
}
