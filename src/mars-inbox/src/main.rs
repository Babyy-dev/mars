//! mars-inbox: one small daemon per messaging service, no UI of its own.
//! The shell shows what these report.

mod audio;
mod bus;
mod chat_notes;
mod notify;
mod screen;
mod store;
mod telegram;
mod voice;
mod whatsapp;

use std::path::PathBuf;

use anyhow::{Result, bail};

/// Where this setup keeps its state: `~/.local/state/mars` (the shell's files are there too).
pub fn state_root() -> Result<PathBuf> {
    let base = match std::env::var_os("XDG_STATE_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => match std::env::var_os("HOME") {
            Some(home) => PathBuf::from(home).join(".local/state"),
            None => bail!("neither XDG_STATE_HOME nor HOME is set"),
        },
    };
    Ok(base.join("mars"))
}

/// Where a service keeps its session and store: `~/.local/state/mars/inbox/<service>`.
pub fn state_dir(service: &str) -> Result<PathBuf> {
    let dir = state_root()?.join("inbox").join(service);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Where a service keeps what can be fetched again: `~/.cache/mars/inbox/<service>`.
pub fn cache_dir(service: &str) -> Result<PathBuf> {
    let base = match std::env::var_os("XDG_CACHE_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => match std::env::var_os("HOME") {
            Some(home) => PathBuf::from(home).join(".cache"),
            None => bail!("neither XDG_CACHE_HOME nor HOME is set"),
        },
    };
    let dir = base.join("mars/inbox").join(service);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,mars_inbox=info"))
        .init();
    match std::env::args().nth(1).as_deref() {
        Some("whatsapp") => whatsapp::run().await,
        Some("telegram") => telegram::run().await,
        _ => bail!("usage: mars-inbox whatsapp|telegram"),
    }
}
