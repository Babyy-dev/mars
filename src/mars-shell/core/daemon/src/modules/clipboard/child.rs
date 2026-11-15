use std::io;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::options;

const GIVE_UP_AFTER: Duration = Duration::from_secs(20);

pub(super) struct Finished {
    pub succeeded: bool,
    pub stdout: Vec<u8>,
}

#[must_use]
pub(super) fn command(program: &str) -> Command {
    let mut command = Command::new(program);
    command
        .env_remove("LD_PRELOAD")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    match options::user_dir("XDG_CACHE_HOME") {
        Some(dir) => command.env("XDG_CACHE_HOME", dir),
        None => command.env_remove("XDG_CACHE_HOME"),
    };
    command
}

pub(super) async fn run(command: Command) -> io::Result<Finished> {
    run_with_input(command, None).await
}

pub(super) async fn run_with_input(
    mut command: Command,
    input: Option<Vec<u8>>,
) -> io::Result<Finished> {
    if input.is_some() {
        command.stdin(Stdio::piped());
    }
    let mut child = command.spawn()?;
    let stdin = child.stdin.take();
    let feed = async move {
        if let (Some(bytes), Some(mut stdin)) = (input, stdin) {
            stdin.write_all(&bytes).await.ok();
        }
    };
    let finished = async { tokio::join!(feed, child.wait_with_output()).1 };
    let output = tokio::time::timeout(GIVE_UP_AFTER, finished)
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "timed out"))??;
    Ok(Finished {
        succeeded: output.status.success(),
        stdout: output.stdout,
    })
}
