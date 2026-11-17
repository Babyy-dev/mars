use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use tokio::task::JoinSet;
use tokio::time::Instant;

use super::download;
use super::recolouring;
use crate::mailbox::{Cmd, CmdError, Reply};
use crate::util::http::hex;
use crate::util::xdg;

const THUMB_WIDTH: u32 = 800;
const THUMB_HEIGHT: u32 = 500;
const KEPT_FOR: Duration = Duration::from_mins(10);
const DOWNLOADS_AT_ONCE: usize = 3;
const THUMB_EXTENSION: &str = "jpg";
const WEB: &str = "https://";

type Made = (String, Result<PathBuf, CmdError>);

#[derive(Default)]
pub(super) struct Thumbs {
    asked: HashMap<String, Vec<Reply>>,
    queue: VecDeque<String>,
    pub running: JoinSet<Made>,
    pub next_sweep: Option<Instant>,
}

fn thumbs_dir() -> PathBuf {
    xdg::dir("XDG_CACHE_HOME", ".cache").join("mars/wallpapers/thumbs")
}

fn thumb_name(url: &str) -> String {
    hex(&Sha1::digest(url.as_bytes()))
}

fn touched(file: &Path) -> bool {
    fs::File::options()
        .write(true)
        .open(file)
        .and_then(|opened| opened.set_modified(SystemTime::now()))
        .is_ok()
}

fn path_answer(path: &Path) -> Value {
    json!({"path": path})
}

impl Thumbs {
    pub(super) fn ask(&mut self, cmd: Cmd) {
        let Some(url) = cmd
            .args
            .get("url")
            .and_then(Value::as_str)
            .filter(|url| url.starts_with(WEB))
        else {
            return cmd
                .reply
                .err(CmdError::bad_request("url: an https address".into()));
        };
        let kept = thumbs_dir().join(format!("{}.{THUMB_EXTENSION}", thumb_name(url)));
        if touched(&kept) {
            self.sweep_by(Instant::now() + KEPT_FOR);
            return cmd.reply.ok(path_answer(&kept));
        }
        if let Some(waiting) = self.asked.get_mut(url) {
            waiting.push(cmd.reply);
            return;
        }
        self.asked.insert(url.to_string(), vec![cmd.reply]);
        self.queue.push_back(url.to_string());
        self.start_more();
    }

    fn start_more(&mut self) {
        while self.running.len() < DOWNLOADS_AT_ONCE {
            let Some(url) = self.queue.pop_front() else {
                return;
            };
            self.running.spawn(async move {
                let made = made(&url).await;
                (url, made)
            });
        }
    }

    pub(super) fn finished(&mut self, (url, made): Made) {
        if made.is_ok() {
            self.sweep_by(Instant::now() + KEPT_FOR);
        }
        for reply in self.asked.remove(&url).unwrap_or_default() {
            reply.send(made.as_deref().map(path_answer).map_err(Clone::clone));
        }
        self.start_more();
    }

    fn sweep_by(&mut self, at: Instant) {
        self.next_sweep = Some(self.next_sweep.map_or(at, |planned| planned.min(at)));
    }

    pub(super) async fn sweep(&mut self) {
        let left = tokio::task::spawn_blocking(|| oldest_kept(&thumbs_dir())).await;
        self.next_sweep = match left {
            Ok(Some(age)) => Some(Instant::now() + KEPT_FOR.saturating_sub(age)),
            Ok(None) => None,
            Err(error) => {
                log::warn!("sweeping the thumbnails: {error}");
                None
            }
        };
    }
}

fn oldest_kept(folder: &Path) -> Option<Duration> {
    let entries = fs::read_dir(folder).ok()?;
    let mut oldest = None;
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let age = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|modified| SystemTime::now().duration_since(modified).ok())
            .unwrap_or_default();
        if age >= KEPT_FOR {
            if let Err(error) = fs::remove_file(&path) {
                log::debug!("{}: {error}", path.display());
            }
            continue;
        }
        oldest = Some(oldest.map_or(age, |known: Duration| known.max(age)));
    }
    oldest
}

async fn made(url: &str) -> Result<PathBuf, CmdError> {
    let folder = thumbs_dir();
    tokio::fs::create_dir_all(&folder)
        .await
        .map_err(|error| CmdError::new("failed", format!("{}: {error}", folder.display())))?;
    let name = thumb_name(url);
    let download = folder.join(format!("{name}.download"));
    let shrinking = folder.join(format!("{name}.shrinking"));
    let kept = folder.join(format!("{name}.{THUMB_EXTENSION}"));
    let fetched = download::downloaded(url, &download).await;
    let shrunk = match fetched {
        Ok(()) => {
            let cover = format!("{THUMB_WIDTH}x{THUMB_HEIGHT}");
            recolouring::shrunk(&download, shrinking, &cover).await
        }
        Err(error) => Err(error),
    };
    if let Err(error) = tokio::fs::remove_file(&download).await {
        log::debug!("{}: {error}", download.display());
    }
    let shrunk = shrunk?;
    tokio::fs::rename(&shrunk, &kept)
        .await
        .map_err(|error| CmdError::new("failed", error.to_string()))?;
    Ok(kept)
}
