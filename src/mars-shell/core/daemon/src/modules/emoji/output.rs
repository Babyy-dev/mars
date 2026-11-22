use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::process::Command;
use tokio::time::{self, Instant};

use crate::util::clipboard::{self, CopyError};

const CARET_SOCKET: &str = "mars-caret.sock";
const CARET_LIMIT: Duration = Duration::from_secs(2);
const CARET_ANSWER_BYTES: usize = 8;
const FOCUS_RETURNS_WITHIN: Duration = Duration::from_millis(110);

#[derive(Debug, Error)]
pub(super) enum OutputError {
    #[error("{program}: {source}")]
    Run {
        program: &'static str,
        source: io::Error,
    },
    #[error("{0} failed")]
    Failed(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StickerUse {
    Copy,
    Paste,
}

async fn run(program: &'static str, args: &[&str]) -> Result<(), OutputError> {
    let status = Command::new(program)
        .args(args)
        .env_remove("LD_PRELOAD")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
        .map_err(|source| OutputError::Run { program, source })?;
    if status.success() {
        Ok(())
    } else {
        Err(OutputError::Failed(program))
    }
}

fn copy_failed(error: CopyError) -> OutputError {
    match error {
        CopyError::Run(source) => OutputError::Run {
            program: "wl-copy",
            source,
        },
        CopyError::Failed => OutputError::Failed("wl-copy"),
    }
}

fn caret_socket() -> PathBuf {
    mars_core_proto::paths::runtime_dir().join(CARET_SOCKET)
}

async fn caret_committed(text: &str) -> io::Result<bool> {
    let mut caret = UnixStream::connect(caret_socket()).await?;
    caret.write_all(text.as_bytes()).await?;
    caret.shutdown().await?;
    let mut answer = [0u8; CARET_ANSWER_BYTES];
    let read = caret.read(&mut answer).await?;
    Ok(answer[..read].starts_with(b"ok"))
}

pub(super) async fn type_text(text: &str) -> Result<(), OutputError> {
    let focus_is_back = Instant::now() + FOCUS_RETURNS_WITHIN;
    if let Ok(Ok(true)) = time::timeout(CARET_LIMIT, caret_committed(text)).await {
        return Ok(());
    }
    time::sleep_until(focus_is_back).await;
    run("wtype", &["--", text]).await
}

pub(super) async fn copy(text: &str) -> Result<(), OutputError> {
    clipboard::copy_text(text).await.map_err(copy_failed)
}

pub(super) async fn put_sticker(
    file: &Path,
    asked: Instant,
    sticker_use: StickerUse,
) -> Result<(), OutputError> {
    let png = tokio::fs::read(file)
        .await
        .map_err(|source| OutputError::Run {
            program: "wl-copy",
            source,
        })?;
    clipboard::copy_bytes(Some("image/png"), &png)
        .await
        .map_err(copy_failed)?;
    if sticker_use == StickerUse::Copy {
        return Ok(());
    }
    time::sleep_until(asked + FOCUS_RETURNS_WITHIN).await;
    run("wtype", &["-M", "ctrl", "-k", "v", "-m", "ctrl"]).await
}
