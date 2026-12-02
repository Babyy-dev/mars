use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

use sha1::{Digest, Sha1};
use thiserror::Error;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;

use crate::util::recently_used;
use mars_fetch::download::{self, DownloadError};
use mars_fetch::http;

const DOWNLOADS_AT_ONCE: usize = 4;
const PART_SUFFIX: &str = "part";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub(super) enum FetchFailure {
    #[error("offline")]
    Offline,
    #[error("the download failed")]
    Failed,
    #[error("the download couldn't be kept")]
    NotKept,
    #[error("the module stopped fetching")]
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Remote {
    pub url: String,
    pub file: PathBuf,
    pub max_bytes: u64,
}

impl Remote {
    #[must_use]
    pub(super) fn kept_in(folder: &Path, url: &str, extension: &str, max_bytes: u64) -> Remote {
        let name = http::hex(&Sha1::digest(url.as_bytes()));
        Remote {
            url: url.to_string(),
            file: folder.join(format!("{name}.{extension}")),
            max_bytes,
        }
    }
}

pub(super) struct FetchAsk {
    remote: Remote,
    answer: oneshot::Sender<Result<PathBuf, FetchFailure>>,
}

#[derive(Clone)]
pub(super) struct Fetcher {
    asks: mpsc::UnboundedSender<FetchAsk>,
}

impl Fetcher {
    pub(super) async fn fetched(&self, remote: Remote) -> Result<PathBuf, FetchFailure> {
        if recently_used::touched(&remote.file) {
            return Ok(remote.file);
        }
        let (answer, answered) = oneshot::channel();
        self.asks
            .send(FetchAsk { remote, answer })
            .map_err(|_| FetchFailure::Stopped)?;
        answered.await.map_err(|_| FetchFailure::Stopped)?
    }
}

type Done = (PathBuf, Result<(), FetchFailure>);

pub(super) struct Fetching {
    pub asks: mpsc::UnboundedReceiver<FetchAsk>,
    waiting: HashMap<PathBuf, Vec<oneshot::Sender<Result<PathBuf, FetchFailure>>>>,
    queue: VecDeque<Remote>,
    pub running: JoinSet<Done>,
}

impl Fetching {
    #[must_use]
    pub(super) fn started() -> (Fetching, Fetcher) {
        let (sender, asks) = mpsc::unbounded_channel();
        let fetching = Fetching {
            asks,
            waiting: HashMap::new(),
            queue: VecDeque::new(),
            running: JoinSet::new(),
        };
        (fetching, Fetcher { asks: sender })
    }

    pub(super) fn ask(&mut self, ask: FetchAsk) {
        let file = ask.remote.file.clone();
        if let Some(waiting) = self.waiting.get_mut(&file) {
            waiting.push(ask.answer);
            return;
        }
        self.waiting.insert(file, vec![ask.answer]);
        self.queue.push_back(ask.remote);
        self.start_more();
    }

    fn start_more(&mut self) {
        while self.running.len() < DOWNLOADS_AT_ONCE {
            let Some(remote) = self.queue.pop_front() else {
                return;
            };
            self.running.spawn(async move {
                let kept = kept_download(&remote).await;
                (remote.file, kept)
            });
        }
    }

    pub(super) fn finished(&mut self, (file, kept): Done) {
        for answer in self.waiting.remove(&file).unwrap_or_default() {
            let reached = answer.send(kept.map(|()| file.clone()));
            if reached.is_err() {
                log::debug!("{}: nobody waits for it any more", file.display());
            }
        }
        self.start_more();
    }
}

async fn kept_download(remote: &Remote) -> Result<(), FetchFailure> {
    let Some(folder) = remote.file.parent() else {
        return Err(FetchFailure::NotKept);
    };
    if let Err(error) = tokio::fs::create_dir_all(folder).await {
        log::warn!("{}: {error}", folder.display());
        return Err(FetchFailure::NotKept);
    }
    let part = remote.file.with_extension(PART_SUFFIX);
    download::downloaded(&remote.url, &part, remote.max_bytes)
        .await
        .map_err(|error| match error {
            DownloadError::Offline => FetchFailure::Offline,
            DownloadError::TooLarge(_) | DownloadError::Failed => FetchFailure::Failed,
        })?;
    tokio::fs::rename(&part, &remote.file)
        .await
        .map_err(|error| {
            log::warn!("{}: {error}", remote.file.display());
            FetchFailure::NotKept
        })
}
