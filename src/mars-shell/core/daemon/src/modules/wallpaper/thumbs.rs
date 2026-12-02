use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use tokio::sync::Semaphore;
use tokio::task::{Id, JoinError, JoinSet};

use super::download;
use super::names;
use super::recolouring;
use super::repo_listings::RepoListings;
use super::scheme_collections::SchemeCollections;
use crate::mailbox::{Cmd, CmdError, Reply};
use crate::util::recently_used;
use crate::util::xdg;
use mars_fetch::download as plain_download;
use mars_fetch::http;
use mars_wallpaper_collections::{BlobSha, MadeAhead, THUMB_EXTENSION, THUMB_HEIGHT, THUMB_WIDTH};

const DOWNLOADS_AT_ONCE: usize = 8;
const SHRINKS_AT_ONCE: usize = 2;
const WEB: &str = "https://";
const MADE_AHEAD_MAX_BYTES: u64 = 512 * 1024;

pub(super) struct Named {
    asked: Asked,
    blob_sha: Result<Option<BlobSha>, CmdError>,
}

struct Asked {
    url: String,
    reply: Reply,
}

struct Wanted {
    url: String,
    name: String,
    made_ahead: Option<MadeAhead>,
}

pub(super) struct Thumbs {
    asked: HashMap<String, Vec<Reply>>,
    queue: VecDeque<Wanted>,
    pub(super) running: JoinSet<Result<PathBuf, CmdError>>,
    name_of_task: HashMap<Id, String>,
    pub(super) naming: JoinSet<Named>,
    shrink_turns: Arc<Semaphore>,
}

#[must_use]
fn thumbs_dir() -> PathBuf {
    xdg::cache().join("mars/wallpapers/thumbs")
}

#[must_use]
fn thumb_name(url: &str, blob_sha: Option<&BlobSha>) -> String {
    let of_url = http::hex(&Sha1::digest(url.as_bytes()));
    match blob_sha {
        Some(blob_sha) => format!("{of_url}-{blob_sha}"),
        None => of_url,
    }
}

#[must_use]
fn path_answer(path: &Path) -> Value {
    json!({"path": path})
}

impl Default for Thumbs {
    fn default() -> Thumbs {
        Thumbs {
            asked: HashMap::new(),
            queue: VecDeque::new(),
            running: JoinSet::new(),
            name_of_task: HashMap::new(),
            naming: JoinSet::new(),
            shrink_turns: Arc::new(Semaphore::new(SHRINKS_AT_ONCE)),
        }
    }
}

impl Thumbs {
    pub(super) fn ask(&mut self, cmd: Cmd, listings: &Arc<RepoListings>) {
        let Some(url) = cmd
            .args
            .get("url")
            .and_then(Value::as_str)
            .filter(|url| url.starts_with(WEB))
            .map(str::to_owned)
        else {
            return cmd
                .reply
                .err(CmdError::bad_request("url: an https address".into()));
        };
        let asked = Asked {
            url,
            reply: cmd.reply,
        };
        let listings = Arc::clone(listings);
        self.naming.spawn(async move {
            let blob_sha = listings.sha_of(&asked.url).await;
            Named { asked, blob_sha }
        });
    }

    pub(super) fn named(
        &mut self,
        task: Result<Named, JoinError>,
        scheme_collections: &SchemeCollections,
    ) {
        let named = match task {
            Ok(named) => named,
            Err(error) => {
                log::warn!("naming a thumbnail: {error}");
                return;
            }
        };
        match named.blob_sha {
            Ok(blob_sha) => self.wanted(named.asked, blob_sha, scheme_collections),
            Err(error) => named.asked.reply.err(error),
        }
    }

    fn wanted(
        &mut self,
        asked: Asked,
        blob_sha: Option<BlobSha>,
        scheme_collections: &SchemeCollections,
    ) {
        let name = thumb_name(&asked.url, blob_sha.as_ref());
        let kept = thumbs_dir().join(format!("{name}.{THUMB_EXTENSION}"));
        if recently_used::touched(&kept) {
            return asked.reply.ok(path_answer(&kept));
        }
        if let Some(waiting) = self.asked.get_mut(&name) {
            waiting.push(asked.reply);
            return;
        }
        let made_ahead = blob_sha
            .filter(|_| scheme_collections.offers_by_default(&names::origin_of_url(&asked.url)))
            .map(MadeAhead::for_blob);
        self.asked.insert(name.clone(), vec![asked.reply]);
        self.queue.push_back(Wanted {
            url: asked.url,
            name,
            made_ahead,
        });
        self.start_more();
    }

    fn start_more(&mut self) {
        while self.running.len() < DOWNLOADS_AT_ONCE {
            let Some(wanted) = self.queue.pop_front() else {
                return;
            };
            let name = wanted.name.clone();
            let shrink_turns = Arc::clone(&self.shrink_turns);
            let task = self
                .running
                .spawn(async move { made(&wanted, &shrink_turns).await });
            self.name_of_task.insert(task.id(), name);
        }
    }

    pub(super) fn reaped(&mut self, task: Result<(Id, Result<PathBuf, CmdError>), JoinError>) {
        let (task, answer) = match task {
            Ok((task, thumb)) => (task, thumb.map(|thumb| path_answer(&thumb))),
            Err(error) => {
                log::warn!("a thumbnail's task: {error}");
                let ended = CmdError::new("internal", "the thumbnail's task ended".into());
                (error.id(), Err(ended))
            }
        };
        let waiting = self
            .name_of_task
            .remove(&task)
            .and_then(|name| self.asked.remove(&name));
        for reply in waiting.unwrap_or_default() {
            reply.send(answer.clone());
        }
        self.start_more();
    }
}

async fn fetched_made_ahead(made_ahead: Option<&MadeAhead>, into: &Path) -> bool {
    let Some(made_ahead) = made_ahead else {
        return false;
    };
    plain_download::downloaded(&made_ahead.url(), into, MADE_AHEAD_MAX_BYTES)
        .await
        .is_ok()
}

async fn shrunk_here(
    url: &str,
    download: &Path,
    into: PathBuf,
    shrink_turns: &Semaphore,
) -> Result<PathBuf, CmdError> {
    let fetched = download::downloaded(url, download).await;
    let shrunk = match fetched {
        Ok(()) => {
            let cover = format!("{THUMB_WIDTH}x{THUMB_HEIGHT}");
            let _shrink_turn = shrink_turns.acquire().await;
            recolouring::shrunk(download, into, &cover).await
        }
        Err(error) => Err(error),
    };
    if let Err(error) = tokio::fs::remove_file(download).await {
        log::debug!("{}: {error}", download.display());
    }
    shrunk
}

async fn made(wanted: &Wanted, shrink_turns: &Semaphore) -> Result<PathBuf, CmdError> {
    let folder = thumbs_dir();
    tokio::fs::create_dir_all(&folder)
        .await
        .map_err(|error| CmdError::new("failed", format!("{}: {error}", folder.display())))?;
    let name = &wanted.name;
    let download = folder.join(format!("{name}.download"));
    let shrinking = folder.join(format!("{name}.shrinking"));
    let kept = folder.join(format!("{name}.{THUMB_EXTENSION}"));
    let shrunk = if fetched_made_ahead(wanted.made_ahead.as_ref(), &shrinking).await {
        shrinking
    } else {
        shrunk_here(&wanted.url, &download, shrinking, shrink_turns).await?
    };
    tokio::fs::rename(&shrunk, &kept)
        .await
        .map_err(|error| CmdError::new("failed", error.to_string()))?;
    Ok(kept)
}
