use std::collections::BTreeMap;
use std::convert::Infallible;
use std::fmt::Write;
use std::io::Error as IoError;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::json;
use sha1::{Digest, Sha1};
use tokio::task::JoinSet;
use tokio::time::Instant;

use super::catalog::{Remote, Source};
use super::events::Group;
use super::fetching::{self, Order};
use crate::mailbox::{CmdError, Reply};
use crate::modules::clicks::{self, Cuts, Typing};
use crate::util::http;
use crate::util::recently_used;
use crate::util::xdg;

const KEPT_FOR: Duration = Duration::from_mins(10);
const BURST_EXTENSION: &str = "wav";

pub(super) struct Fetched {
    serial: u64,
    group: Group,
    file: Result<PathBuf, CmdError>,
    reply: Reply,
}

#[derive(Default)]
pub(super) struct Previews {
    pub running: JoinSet<Fetched>,
    latest: u64,
    pub next_sweep: Option<Instant>,
}

pub(super) struct Single {
    pub remote: Remote,
    pub label: String,
    pub group: Group,
}

pub(super) struct Burst {
    pub typing: Typing,
    pub label: String,
    pub group: Group,
    pub cuts: Cuts<Source>,
}

fn preview_dir() -> PathBuf {
    xdg::dir("XDG_CACHE_HOME", ".cache").join("mars/sounds/preview")
}

fn cached_file(remote: &Remote) -> PathBuf {
    preview_dir().join(format!("{}.{}", remote.key(), remote.extension()))
}

fn source_key(source: &Source) -> String {
    match source {
        Source::Installed(path) => path.display().to_string(),
        Source::Remote(remote) => remote.key(),
    }
}

fn burst_file(burst: &Burst) -> PathBuf {
    let mut described = format!("burst {:?}", burst.typing);
    for (cut, source) in burst.cuts.entries() {
        write!(described, " {cut}={}", source_key(source))
            .expect("writing to a String never fails");
    }
    let key = http::hex(&Sha1::digest(described.as_bytes()));
    preview_dir().join(format!("{key}.{BURST_EXTENSION}"))
}

fn incoming(file: &Path, serial: u64) -> PathBuf {
    fetching::with_suffix(file, &format!("incoming-{serial}"))
}

fn io_failure(path: &Path) -> impl FnOnce(IoError) -> CmdError + '_ {
    move |error| CmdError::new("failed", format!("{}: {error}", path.display()))
}

impl Previews {
    pub(super) fn superseded(&mut self) {
        self.latest += 1;
    }

    pub(super) fn ask(&mut self, single: Single, reply: Reply) -> Option<(PathBuf, Reply)> {
        let cached = cached_file(&single.remote);
        let group = single.group;
        self.cached_or_made(cached, group, reply, move |cached, serial| async move {
            made(single, cached, serial).await
        })
    }

    pub(super) fn ask_burst(&mut self, burst: Burst, reply: Reply) -> Option<(PathBuf, Reply)> {
        let cached = burst_file(&burst);
        let group = burst.group;
        self.cached_or_made(cached, group, reply, move |cached, serial| async move {
            burst_made(burst, cached, serial).await
        })
    }

    fn cached_or_made<Making>(
        &mut self,
        cached: PathBuf,
        group: Group,
        reply: Reply,
        making: impl FnOnce(PathBuf, u64) -> Making,
    ) -> Option<(PathBuf, Reply)>
    where
        Making: Future<Output = Result<PathBuf, CmdError>> + Send + 'static,
    {
        self.superseded();
        if recently_used::touched(&cached) {
            self.sweep_by(Instant::now() + KEPT_FOR);
            return Some((cached, reply));
        }
        let serial = self.latest;
        let made = making(cached, serial);
        self.running.spawn(async move {
            Fetched {
                serial,
                group,
                file: made.await,
                reply,
            }
        });
        None
    }

    pub(super) fn finished(&mut self, fetched: Fetched) -> Option<(PathBuf, Group)> {
        let Fetched {
            serial,
            group,
            file,
            reply,
        } = fetched;
        match file {
            Ok(file) => {
                self.sweep_by(Instant::now() + KEPT_FOR);
                reply.ok(json!({}));
                (serial == self.latest).then_some((file, group))
            }
            Err(error) => {
                reply.err(error);
                None
            }
        }
    }

    fn sweep_by(&mut self, at: Instant) {
        self.next_sweep = Some(self.next_sweep.map_or(at, |planned| planned.min(at)));
    }

    pub(super) async fn sweep(&mut self) {
        let left = tokio::task::spawn_blocking(|| {
            recently_used::oldest_kept_after_sweep(&preview_dir(), KEPT_FOR)
        })
        .await;
        self.next_sweep = match left {
            Ok(Some(age)) => Some(Instant::now() + KEPT_FOR.saturating_sub(age)),
            Ok(None) => None,
            Err(error) => {
                log::warn!("sweeping the sound previews: {error}");
                None
            }
        };
    }
}

async fn preview_dir_made() -> Result<(), CmdError> {
    let folder = preview_dir();
    tokio::fs::create_dir_all(&folder)
        .await
        .map_err(io_failure(&folder))
}

async fn made(single: Single, cached: PathBuf, serial: u64) -> Result<PathBuf, CmdError> {
    preview_dir_made().await?;
    let into = incoming(&cached, serial);
    let order = Order {
        remote: single.remote,
        into: into.clone(),
        label: single.label,
    };
    fetching::fetched_all(vec![order]).await?;
    tokio::fs::rename(&into, &cached)
        .await
        .map_err(io_failure(&cached))?;
    Ok(cached)
}

async fn burst_made(burst: Burst, cached: PathBuf, serial: u64) -> Result<PathBuf, CmdError> {
    preview_dir_made().await?;
    let mut orders: BTreeMap<PathBuf, Order> = BTreeMap::new();
    let Ok(files) = burst.cuts.try_map(|cut, source| {
        let remote = match source {
            Source::Installed(path) => return Ok::<PathBuf, Infallible>(path.clone()),
            Source::Remote(remote) => remote,
        };
        let file = cached_file(remote);
        if !recently_used::touched(&file) {
            orders.insert(
                file.clone(),
                Order {
                    remote: remote.clone(),
                    into: incoming(&file, serial),
                    label: format!("{} {cut}", burst.label),
                },
            );
        }
        Ok(file)
    });
    fetching::fetched_all(orders.values().cloned().collect()).await?;
    for (file, order) in &orders {
        tokio::fs::rename(&order.into, file)
            .await
            .map_err(io_failure(file))?;
    }
    let wav = clicks::burst_wav(&files, burst.typing)
        .await
        .map_err(|error| CmdError::new("failed", error.to_string()))?;
    let into = incoming(&cached, serial);
    tokio::fs::write(&into, wav)
        .await
        .map_err(io_failure(&into))?;
    tokio::fs::rename(&into, &cached)
        .await
        .map_err(io_failure(&cached))?;
    Ok(cached)
}
