use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use super::Reader;
use super::commands::{arg, arg_key};
use crate::mailbox::{Cmd, CmdError};

const WAIT: Duration = Duration::from_secs(5);
const NOT_COPIED: &str = "Couldn't copy it";

fn image_type(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        "bmp" => Some("image/bmp"),
        _ => None,
    }
}

fn file_uri(path: &str) -> String {
    let mut uri = String::from("file://");
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            uri.push('%');
            for nibble in [byte >> 4, byte & 15] {
                uri.extend(char::from_digit(u32::from(nibble), 16).map(|c| c.to_ascii_uppercase()));
            }
        }
    }
    uri
}

async fn wl_copy(mime: &str, input: Vec<u8>) -> bool {
    let child = Command::new("wl-copy")
        .args(["--type", mime])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn();
    let Ok(mut child) = child else {
        return false;
    };
    let fed = async {
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(&input).await?;
        }
        child.wait().await
    };
    matches!(tokio::time::timeout(WAIT, fed).await, Ok(Ok(status)) if status.success())
}

async fn copy_file(kind: &str, path: &str) -> bool {
    if kind == "video" {
        let list = format!("{}\r\n", file_uri(path));
        return wl_copy("text/uri-list", list.into_bytes()).await;
    }
    let Some(mime) = image_type(Path::new(path)) else {
        return false;
    };
    match tokio::fs::read(path).await {
        Ok(bytes) => wl_copy(mime, bytes).await,
        Err(_) => false,
    }
}

impl Reader {
    pub(super) fn copy_media(&self, cmd: Cmd) {
        let key = arg_key(&cmd);
        let found = self
            .conversations
            .get(&key)
            .and_then(|c| c.model.media_file(&arg(&cmd, "message")));
        let Some((kind, path)) = found else {
            return cmd.reply.err(CmdError::not_found("no file to copy".into()));
        };
        self.ctx.spawn(async move {
            if copy_file(&kind, &path).await {
                cmd.reply.ok(serde_json::json!({}));
            } else {
                cmd.reply.err(CmdError::new("failed", NOT_COPIED.into()));
            }
        });
    }
}
