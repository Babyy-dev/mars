use std::io;
use std::process::Stdio;
use std::time::Duration;

use thiserror::Error;
use tokio::time::{self, Instant};

use super::child;
use super::items::Item;
use crate::util::clipboard::{self, CopyError};

const PASTE_DELAY: Duration = Duration::from_millis(120);

#[derive(Debug, Error)]
pub(super) enum OutputError {
    #[error("cliphist couldn't decode it")]
    Decode,
    #[error("{program}: {source}")]
    Run {
        program: &'static str,
        source: io::Error,
    },
    #[error("{0} failed")]
    Failed(&'static str),
}

async fn run(
    program: &'static str,
    command: tokio::process::Command,
    input: Option<Vec<u8>>,
) -> Result<(), OutputError> {
    let finished = child::run_with_input(command, input)
        .await
        .map_err(|source| OutputError::Run { program, source })?;
    if finished.succeeded {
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

pub(super) async fn copy(item: &Item) -> Result<(), OutputError> {
    let mut decode = child::command("cliphist");
    decode.args(["decode", &item.id]);
    let decoded = child::run(decode)
        .await
        .map_err(|source| OutputError::Run {
            program: "cliphist",
            source,
        })?;
    if !decoded.succeeded {
        return Err(OutputError::Decode);
    }
    clipboard::copy_bytes(item.mime().as_deref(), &decoded.stdout)
        .await
        .map_err(copy_failed)
}

pub(super) async fn copy_text(text: &str) -> Result<(), OutputError> {
    clipboard::copy_text(text).await.map_err(copy_failed)
}

pub(super) async fn copy_secret(text: &str) -> Result<(), OutputError> {
    clipboard::copy_secret(text).await.map_err(copy_failed)
}

pub(super) async fn delete(item: &Item) -> Result<(), OutputError> {
    let mut cliphist = child::command("cliphist");
    cliphist.stdout(Stdio::null()).arg("delete");
    let finished = child::run_with_input(cliphist, Some(item.line.clone().into_bytes()))
        .await
        .map_err(|source| OutputError::Run {
            program: "cliphist",
            source,
        })?;
    if !finished.succeeded {
        log::info!("clipboard: cliphist couldn't delete item {}", item.id);
    }
    Ok(())
}

pub(super) async fn paste(item: &Item) -> Result<(), OutputError> {
    let focus_is_back = Instant::now() + PASTE_DELAY;
    copy(item).await?;
    time::sleep_until(focus_is_back).await;
    let mut wtype = child::command("wtype");
    wtype.args(["-M", "ctrl", "-k", "v", "-m", "ctrl"]);
    run("wtype", wtype, None).await
}
