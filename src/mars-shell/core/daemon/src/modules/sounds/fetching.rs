use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs::File;
use std::io;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use thiserror::Error;
use tokio::process::Command;
use tokio::task::{JoinError, JoinSet};

use super::catalog::{Cut, Remote};
use crate::mailbox::CmdError;
use crate::util::download::{self, DownloadError};

const MAX_SOUND_BYTES: u64 = 32 * 1024 * 1024;
const FFMPEG: &str = "ffmpeg";
const VORBIS_QUALITY: &str = "6";
const MILLIS_PER_SECOND: u128 = 1000;
const DOWNLOADS_AT_ONCE: usize = 4;
const CHECKS_AT_ONCE: usize = 4;
const WHOLE: &str = "anull";
const PLAYED_FOR: &str = "out_time_us=";
const HEADER_BYTES: usize = 12;
const OGG_MAGIC: &[u8] = b"OggS";
const FLAC_MAGIC: &[u8] = b"fLaC";
const RIFF_MAGIC: &[u8] = b"RIFF";
const WAVE_MAGIC: &[u8] = b"WAVE";
const WAVE_MAGIC_AT: usize = 8;

#[derive(Debug, Error)]
pub(super) enum FetchError {
    #[error("Offline")]
    Offline,
    #[error("Couldn't download the sound")]
    Download,
    #[error("{0} isn't a sound file")]
    NotSound(String),
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("fetching a sound stopped: {0}")]
    Stopped(#[from] JoinError),
}

impl From<FetchError> for CmdError {
    fn from(error: FetchError) -> CmdError {
        match error {
            FetchError::Offline => CmdError::unavailable(error.to_string()),
            _ => CmdError::new("failed", error.to_string()),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Order {
    pub remote: Remote,
    pub into: PathBuf,
    pub label: String,
}

pub(super) async fn fetched_all(orders: Vec<Order>) -> Result<(), FetchError> {
    let mut by_url: BTreeMap<String, Vec<Order>> = BTreeMap::new();
    for order in orders {
        by_url
            .entry(order.remote.url.clone())
            .or_default()
            .push(order);
    }
    all_done(
        by_url.into_values().map(fetched_from_one_url),
        DOWNLOADS_AT_ONCE,
    )
    .await
}

async fn all_done<Job>(jobs: impl Iterator<Item = Job>, at_once: usize) -> Result<(), FetchError>
where
    Job: Future<Output = Result<(), FetchError>> + Send + 'static,
{
    let mut waiting = jobs;
    let mut running = JoinSet::new();
    loop {
        while running.len() < at_once {
            let Some(job) = waiting.next() else {
                break;
            };
            running.spawn(job);
        }
        let Some(done) = running.join_next().await else {
            return Ok(());
        };
        done??;
    }
}

async fn fetched_from_one_url(orders: Vec<Order>) -> Result<(), FetchError> {
    let Some(first) = orders.first() else {
        return Ok(());
    };
    let download = with_suffix(&first.into, "download");
    let got = download::downloaded(&first.remote.url, &download, MAX_SOUND_BYTES)
        .await
        .map_err(|error| download_refusal(&error));
    let made = match got {
        Ok(()) => all_made(&download, &orders).await,
        Err(error) => Err(error),
    };
    removed_if_there(&download).await;
    if made.is_err() {
        for order in &orders {
            removed_if_there(&order.into).await;
        }
    }
    made
}

async fn removed_if_there(file: &Path) {
    if let Err(error) = tokio::fs::remove_file(file).await {
        log::debug!("{}: {error}", file.display());
    }
}

async fn all_made(download: &Path, orders: &[Order]) -> Result<(), FetchError> {
    let (converting, as_they_are): (Vec<&Order>, Vec<&Order>) = orders
        .iter()
        .partition(|order| order.remote.needs_converting());
    for order in as_they_are {
        tokio::fs::copy(download, &order.into)
            .await
            .map_err(|source| FetchError::Io {
                path: order.into.clone(),
                source,
            })?;
    }
    converted(download, &converting).await?;
    let checks = orders.iter().cloned().map(|order| async move {
        if plays_for_a_while(&order.into).await {
            Ok(())
        } else {
            Err(FetchError::NotSound(order.label))
        }
    });
    all_done(checks, CHECKS_AT_ONCE).await
}

fn download_refusal(error: &DownloadError) -> FetchError {
    match error {
        DownloadError::Offline => FetchError::Offline,
        DownloadError::NotStarted(_) | DownloadError::TooLarge(_) | DownloadError::Failed => {
            FetchError::Download
        }
    }
}

#[must_use]
pub(super) fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".");
    name.push(suffix);
    PathBuf::from(name)
}

fn seconds(at: Duration) -> String {
    let millis = at.as_millis();
    format!(
        "{}.{:03}",
        millis / MILLIS_PER_SECOND,
        millis % MILLIS_PER_SECOND
    )
}

fn trimmed_to(cut: Cut) -> String {
    format!(
        "atrim=start={}:end={},asetpts=PTS-STARTPTS",
        seconds(cut.start),
        seconds(cut.start + cut.length)
    )
}

fn pieces_graph(orders: &[&Order]) -> String {
    let mut graph = format!("[0:a]asetpts=N/SR/TB,asplit={}", orders.len());
    for index in 0..orders.len() {
        write!(graph, "[whole{index}]").expect("writing to a String never fails");
    }
    for (index, order) in orders.iter().enumerate() {
        let piece = order
            .remote
            .cut
            .map_or_else(|| WHOLE.to_string(), trimmed_to);
        write!(graph, ";[whole{index}]{piece}[piece{index}]")
            .expect("writing to a String never fails");
    }
    graph
}

async fn converted(from: &Path, orders: &[&Order]) -> Result<(), FetchError> {
    let Some(first) = orders.first() else {
        return Ok(());
    };
    let mut ffmpeg = Command::new(FFMPEG);
    ffmpeg
        .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(from)
        .arg("-filter_complex")
        .arg(pieces_graph(orders));
    for (index, order) in orders.iter().enumerate() {
        ffmpeg
            .arg("-map")
            .arg(format!("[piece{index}]"))
            .args(["-map_metadata", "-1", "-c:a", "libvorbis", "-q:a"])
            .arg(VORBIS_QUALITY)
            .args(["-f", "ogg"])
            .arg(&order.into);
    }
    let output = ffmpeg
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|source| FetchError::Io {
            path: PathBuf::from(FFMPEG),
            source,
        })?;
    if output.status.success() {
        return Ok(());
    }
    log::info!(
        "{FFMPEG} {}: {}",
        from.display(),
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Err(FetchError::NotSound(first.label.clone()))
}

pub(super) async fn plays_for_a_while(file: &Path) -> bool {
    let decoded = Command::new(FFMPEG)
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(file)
        .args(["-f", "null", "-progress", "pipe:1", "-"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await;
    let Ok(decoded) = decoded else {
        return false;
    };
    let played_micros = String::from_utf8_lossy(&decoded.stdout)
        .lines()
        .filter_map(|line| line.strip_prefix(PLAYED_FOR)?.trim().parse::<i64>().ok())
        .next_back();
    decoded.status.success() && played_micros.is_some_and(|micros| micros > 0)
}

#[must_use]
pub(super) fn looks_like_sound(file: &Path) -> bool {
    let mut header = [0_u8; HEADER_BYTES];
    let read = File::open(file).and_then(|mut opened| opened.read_exact(&mut header));
    if read.is_err() {
        return false;
    }
    header.starts_with(OGG_MAGIC)
        || header.starts_with(FLAC_MAGIC)
        || (header.starts_with(RIFF_MAGIC) && header[WAVE_MAGIC_AT..].starts_with(WAVE_MAGIC))
}
