use std::collections::{HashMap, HashSet, VecDeque};
use std::env;
use std::f64::consts::PI;
use std::fmt::Write;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use thiserror::Error;
use tokio::fs;
use tokio::process::Command;

use super::{Ev, Reader};
use crate::mailbox::{Cmd, CmdError};
use crate::options;
use crate::util::{py, send_if_listening};

const NOMINATIM: &str = "https://nominatim.openstreetmap.org/search";
const NOMINATIM_AGENT: &str = "mars-shell inbox (place sharing)";
const MATCHES: u32 = 6;
const SHORTEST_QUERY: usize = 2;
const TILE_SERVER: &str = "https://tile.openstreetmap.org";
const TILE_AGENT: &str = "mars-inbox/1.0 (personal desktop messaging client)";
const NOT_AFTER: Duration = Duration::from_secs(8);
const STALL: Duration = Duration::from_mins(10);
const RETRY_AFTER: Duration = Duration::from_mins(1);
const FETCHES_AT_ONCE: usize = 2;
const ZOOM: u32 = 16;
const DRAWN: f64 = 128.0;
const MAP_WIDTH: f64 = 300.0;
const MAP_HEIGHT: f64 = 150.0;
const MOST_LATITUDE: f64 = 85.0511;
const TOLD_TO_SLOW_DOWN: [&str; 2] = ["403", "429"];

#[derive(Debug, Error)]
enum FetchError {
    #[error("curl: {0}")]
    Start(#[from] io::Error),
    #[error("{0}")]
    Refused(String),
    #[error("the answer isn't a list of places: {0}")]
    Unreadable(#[from] serde_json::Error),
}

#[derive(Debug, Error)]
enum TileError {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("answered {0}")]
    Answered(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct TileKey {
    x: u32,
    y: u32,
}

pub(super) enum TileCame {
    Here(TileKey),
    Missing(TileKey),
    SlowDown(TileKey),
}

struct Placed {
    key: TileKey,
    left: f64,
    top: f64,
}

fn tile_of(latitude: f64, longitude: f64) -> (f64, f64) {
    let n = f64::from(1_u32 << ZOOM);
    let lat = latitude.clamp(-MOST_LATITUDE, MOST_LATITUDE).to_radians();
    let x = (longitude + 180.0) / 360.0 * n;
    let y = (1.0 - lat.tan().asinh() / PI) / 2.0 * n;
    (x, y)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "tile numbers are floored, then wrapped into 0..2^16 before conversion"
)]
fn tiles_around(latitude: f64, longitude: f64) -> Vec<Placed> {
    let n = i64::from(1_u32 << ZOOM);
    let (cx, cy) = tile_of(latitude, longitude);
    let (left, top) = (cx - MAP_WIDTH / 2.0 / DRAWN, cy - MAP_HEIGHT / 2.0 / DRAWN);
    let (right, bottom) = (cx + MAP_WIDTH / 2.0 / DRAWN, cy + MAP_HEIGHT / 2.0 / DRAWN);
    let mut out = Vec::new();
    for tx in (left.floor() as i64)..=(right.floor() as i64) {
        for ty in (top.floor() as i64)..=(bottom.floor() as i64) {
            if !(0..n).contains(&ty) {
                continue;
            }
            out.push(Placed {
                key: TileKey {
                    x: tx.rem_euclid(n) as u32,
                    y: ty as u32,
                },
                left: (tx as f64 - left) * DRAWN,
                top: (ty as f64 - top) * DRAWN,
            });
        }
    }
    out
}

pub(super) struct Maps {
    dir: PathBuf,
    server: String,
    here: HashSet<TileKey>,
    asked: HashSet<TileKey>,
    missing: HashMap<TileKey, Instant>,
    stalled_until: Option<Instant>,
    queued: VecDeque<TileKey>,
    in_flight: usize,
}

impl Maps {
    pub(super) fn new() -> Maps {
        let cache = options::user_dir("XDG_CACHE_HOME")
            .filter(|dir| !dir.is_empty())
            .map_or_else(
                || PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".cache"),
                PathBuf::from,
            );
        let server = env::var("MARS_CORE_MAP_TILES")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| TILE_SERVER.into());
        Maps {
            dir: cache.join("mars").join("maps"),
            server,
            here: HashSet::new(),
            asked: HashSet::new(),
            missing: HashMap::new(),
            stalled_until: None,
            queued: VecDeque::new(),
            in_flight: 0,
        }
    }

    fn file(&self, key: TileKey) -> PathBuf {
        self.dir
            .join(ZOOM.to_string())
            .join(key.x.to_string())
            .join(format!("{}.png", key.y))
    }

    pub(super) fn shown(&self, latitude: f64, longitude: f64) -> Vec<Value> {
        tiles_around(latitude, longitude)
            .into_iter()
            .filter(|placed| self.here.contains(&placed.key))
            .map(|placed| json!({"path": self.file(placed.key), "x": placed.left, "y": placed.top}))
            .collect()
    }

    fn wanted(&self, key: TileKey, now: Instant) -> bool {
        !self.here.contains(&key)
            && !self.asked.contains(&key)
            && self
                .missing
                .get(&key)
                .is_none_or(|at| now.duration_since(*at) >= RETRY_AFTER)
    }

    fn may_download(&self, now: Instant) -> bool {
        self.stalled_until.is_none_or(|until| now >= until)
    }

    pub(super) fn came(&mut self, came: &TileCame) -> bool {
        let now = Instant::now();
        let (TileCame::Here(key) | TileCame::Missing(key) | TileCame::SlowDown(key)) = *came;
        self.asked.remove(&key);
        self.in_flight = self.in_flight.saturating_sub(1);
        match came {
            TileCame::Here(_) => {
                self.missing.remove(&key);
                self.here.insert(key)
            }
            TileCame::Missing(_) => {
                self.missing.insert(key, now);
                false
            }
            TileCame::SlowDown(_) => {
                self.missing.insert(key, now);
                self.stalled_until = Some(now + STALL);
                false
            }
        }
    }
}

async fn downloaded(url: &str, file: &Path) -> Result<(), TileError> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).await?;
    }
    let part = file.with_extension("png.part");
    let answer = Command::new("curl")
        .args([
            "-sS",
            "--max-time",
            &NOT_AFTER.as_secs().to_string(),
            "-A",
            TILE_AGENT,
        ])
        .args(["-w", "%{http_code}", "-o"])
        .arg(&part)
        .arg(url)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await?;
    let status = String::from_utf8_lossy(&answer.stdout).trim().to_string();
    if answer.status.success() && status == "200" {
        fs::rename(&part, file).await?;
        return Ok(());
    }
    if fs::remove_file(&part).await.is_err() {
        log::debug!("inbox: no part of {url} to take away");
    }
    Err(TileError::Answered(status))
}

fn place_of(found: &Value) -> Option<Value> {
    let whole = found
        .get("display_name")
        .and_then(Value::as_str)
        .unwrap_or("");
    let name = found
        .get("name")
        .and_then(Value::as_str)
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| whole.split(',').next().unwrap_or(""));
    let address = match whole.strip_prefix(name) {
        Some(rest) => rest.trim_start_matches([',', ' ']),
        None => whole,
    };
    let coordinate = |key: &str| found.get(key).and_then(Value::as_str).and_then(py::float);
    Some(json!({"name": name, "address": address,
                "latitude": coordinate("lat")?, "longitude": coordinate("lon")?}))
}

fn form_quoted(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b' ' => out.push('+'),
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' => {
                out.push(char::from(byte));
            }
            _ => write!(out, "%{byte:02X}").expect("writing to a String can't fail"),
        }
    }
    out
}

async fn places_called(query: &str) -> Result<Vec<Value>, FetchError> {
    let base = env::var("MARS_CORE_NOMINATIM")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| NOMINATIM.into());
    let url = format!(
        "{base}?q={}&format=jsonv2&limit={MATCHES}&addressdetails=0",
        form_quoted(query)
    );
    let answer = Command::new("curl")
        .args(["-sSf", "--max-time", &NOT_AFTER.as_secs().to_string()])
        .args(["-A", NOMINATIM_AGENT, "-H", "Accept-Language: en"])
        .arg(&url)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await?;
    if !answer.status.success() {
        let why = String::from_utf8_lossy(&answer.stderr).trim().to_string();
        return Err(FetchError::Refused(why));
    }
    let found: Vec<Value> = serde_json::from_slice(&answer.stdout)?;
    Ok(found.iter().filter_map(place_of).collect())
}

impl Reader {
    pub(super) fn place_search(&self, cmd: Cmd) {
        let query =
            py::strip(cmd.args.get("query").and_then(Value::as_str).unwrap_or("")).to_string();
        if query.chars().count() < SHORTEST_QUERY {
            return cmd.reply.ok(json!({"places": []}));
        }
        self.ctx.spawn(async move {
            match places_called(&query).await {
                Ok(places) => cmd.reply.ok(json!({"places": places})),
                Err(why) => cmd.reply.err(CmdError::new("failed", why.to_string())),
            }
        });
    }

    pub(super) fn want_tiles(&mut self, latitude: f64, longitude: f64) {
        let now = Instant::now();
        for placed in tiles_around(latitude, longitude) {
            if self.maps.wanted(placed.key, now) {
                self.maps.asked.insert(placed.key);
                self.maps.queued.push_back(placed.key);
            }
        }
        self.fetch_tiles();
    }

    fn fetch_tiles(&mut self) {
        while self.maps.in_flight < FETCHES_AT_ONCE {
            let Some(key) = self.maps.queued.pop_front() else {
                return;
            };
            let downloads = self.ctx.acting().is_ok() && self.maps.may_download(Instant::now());
            self.maps.in_flight += 1;
            let file = self.maps.file(key);
            let url = format!("{}/{ZOOM}/{}/{}.png", self.maps.server, key.x, key.y);
            let tx = self.tx.clone();
            self.ctx.spawn(async move {
                let came = tile_came(key, &file, &url, downloads).await;
                send_if_listening(&tx, Ev::Tile(came));
            });
        }
    }

    pub(super) fn tile_came(&mut self, came: &TileCame) {
        let shown = self.maps.came(came);
        self.fetch_tiles();
        if shown {
            for key in self.conversation_keys() {
                self.publish_conversation(&key);
            }
        }
    }
}

async fn tile_came(key: TileKey, file: &Path, url: &str, downloads: bool) -> TileCame {
    if fs::metadata(file).await.is_ok() {
        return TileCame::Here(key);
    }
    if !downloads {
        return TileCame::Missing(key);
    }
    match downloaded(url, file).await {
        Ok(()) => TileCame::Here(key),
        Err(TileError::Answered(status)) if TOLD_TO_SLOW_DOWN.contains(&status.as_str()) => {
            TileCame::SlowDown(key)
        }
        Err(why) => {
            log::info!("inbox: map tile {url}: {why}");
            TileCame::Missing(key)
        }
    }
}
