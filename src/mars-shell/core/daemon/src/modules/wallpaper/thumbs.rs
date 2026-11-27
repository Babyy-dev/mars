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
use crate::util::download as plain_download;
use crate::util::http::{self, Quoting, hex};
use crate::util::recently_used;
use crate::util::xdg;

const THUMB_WIDTH: u32 = 480;
const THUMB_HEIGHT: u32 = 300;
const THUMB_QUALITY: u8 = 82;
const KEPT_FOR: Duration = Duration::from_hours(7 * 24);
const KEPT_UP_TO_BYTES: u64 = 10 * 1024 * 1024;
const TRIMMED_AFTER: Duration = Duration::from_mins(1);
const DOWNLOADS_AT_ONCE: usize = 8;
const THUMB_EXTENSION: &str = "jpg";
const WEB: &str = "https://";
const RESIZER: &str = "https://wsrv.nl/";
const RESIZED_MAX_BYTES: u64 = 2 * 1024 * 1024;

type Made = (String, Result<PathBuf, CmdError>);

#[derive(Default)]
pub(super) struct Thumbs {
    asked: HashMap<String, Vec<Reply>>,
    queue: VecDeque<String>,
    pub running: JoinSet<Made>,
    pub next_sweep: Option<Instant>,
}

fn thumbs_dir() -> PathBuf {
    xdg::cache().join("mars/wallpapers/thumbs")
}

fn thumb_name(url: &str) -> String {
    hex(&Sha1::digest(url.as_bytes()))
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
        if recently_used::touched(&kept) {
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
            self.sweep_by(Instant::now() + TRIMMED_AFTER);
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
        let left = tokio::task::spawn_blocking(|| {
            let folder = thumbs_dir();
            let left = recently_used::oldest_kept_after_sweep(&folder, KEPT_FOR);
            trim_to_cap(&folder);
            left
        })
        .await;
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

fn trim_to_cap(folder: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let mut thumbs: Vec<(SystemTime, u64, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == THUMB_EXTENSION)
        })
        .filter_map(|path| {
            let meta = fs::metadata(&path).ok()?;
            Some((meta.modified().ok()?, meta.len(), path))
        })
        .collect();
    let mut total: u64 = thumbs.iter().map(|(_, bytes, _)| bytes).sum();
    thumbs.sort_unstable_by_key(|(modified, _, _)| *modified);
    for (_, bytes, path) in thumbs {
        if total <= KEPT_UP_TO_BYTES {
            return;
        }
        match fs::remove_file(&path) {
            Ok(()) => total -= bytes,
            Err(error) => log::debug!("{}: {error}", path.display()),
        }
    }
}

fn resized_url(url: &str) -> String {
    let source = http::quote(url, Quoting::Form);
    format!(
        "{RESIZER}?url={source}&w={THUMB_WIDTH}&h={THUMB_HEIGHT}&fit=cover&output={THUMB_EXTENSION}&q={THUMB_QUALITY}"
    )
}

async fn resized_elsewhere(url: &str, into: &Path) -> bool {
    plain_download::downloaded(&resized_url(url), into, RESIZED_MAX_BYTES)
        .await
        .is_ok()
}

async fn shrunk_here(url: &str, download: &Path, into: PathBuf) -> Result<PathBuf, CmdError> {
    let fetched = download::downloaded(url, download).await;
    let shrunk = match fetched {
        Ok(()) => {
            let cover = format!("{THUMB_WIDTH}x{THUMB_HEIGHT}");
            recolouring::shrunk(download, into, &cover).await
        }
        Err(error) => Err(error),
    };
    if let Err(error) = tokio::fs::remove_file(download).await {
        log::debug!("{}: {error}", download.display());
    }
    shrunk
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
    let shrunk = if resized_elsewhere(url, &shrinking).await {
        shrinking
    } else {
        shrunk_here(url, &download, shrinking).await?
    };
    tokio::fs::rename(&shrunk, &kept)
        .await
        .map_err(|error| CmdError::new("failed", error.to_string()))?;
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_resizer_is_given_the_whole_picture_url_as_one_value() {
        assert_eq!(
            resized_url("https://raw.githubusercontent.com/a/b/HEAD/x%20y.png"),
            "https://wsrv.nl/?url=https%3A%2F%2Fraw.githubusercontent.com%2Fa%2Fb%2FHEAD%2Fx%2520y.png&w=480&h=300&fit=cover&output=jpg&q=82"
        );
    }
}
