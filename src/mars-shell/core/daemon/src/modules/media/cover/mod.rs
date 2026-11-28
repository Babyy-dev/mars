mod accent;
mod decode;
mod download;
#[cfg(test)]
mod goldens;
mod median_cut;
mod resample;
mod rgb_image;

use std::collections::{HashSet, VecDeque};
use std::env;
use std::fs::{self, File};
use std::future;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sha1::{Digest, Sha1};
use tokio::task::JoinSet;

pub(super) use accent::Accent;

use super::text;
use crate::options::Profile;
use crate::util::http::hex;

const ACCENTS_KEPT: usize = 3;
const COVERS_FOLDER: &str = "covers";
const TEST_COVER_URLS: &str = "MARS_CORE_COVER_URLS";

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ArtKey {
    file: PathBuf,
    modified: Option<SystemTime>,
}

impl ArtKey {
    fn as_it_is_now(file: PathBuf) -> ArtKey {
        let modified = fs::metadata(&file).and_then(|m| m.modified()).ok();
        ArtKey { file, modified }
    }

    fn named_by_url(file: PathBuf) -> ArtKey {
        ArtKey {
            file,
            modified: None,
        }
    }
}

enum Done {
    Fetched,
    Accent { key: ArtKey, accent: Accent },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wanted {
    Download,
    CachedOnly,
}

enum Fetchable {
    Any,
    StartingWith(String),
    Nothing,
}

impl Fetchable {
    fn of(profile: Profile) -> Fetchable {
        match profile {
            Profile::Live | Profile::Dev => Fetchable::Any,
            Profile::Test => env::var(TEST_COVER_URLS)
                .ok()
                .filter(|prefix| !prefix.is_empty())
                .map_or(Fetchable::Nothing, Fetchable::StartingWith),
        }
    }

    fn allows(&self, url: &str) -> bool {
        match self {
            Fetchable::Any => true,
            Fetchable::StartingWith(prefix) => url.starts_with(prefix.as_str()),
            Fetchable::Nothing => false,
        }
    }
}

fn touch(file: &Path) {
    let touched = File::options()
        .append(true)
        .open(file)
        .and_then(|f| f.set_modified(SystemTime::now()));
    if let Err(e) = touched {
        log::debug!("media: marking {} as used: {e}", file.display());
    }
}

fn is_web(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

fn cached_file(url: &str, folder: &Path) -> PathBuf {
    let mut hasher = Sha1::new();
    hasher.update(url.as_bytes());
    folder.join(hex(&hasher.finalize()))
}

#[must_use]
fn local_file(url: &str, folder: &Path) -> Option<ArtKey> {
    if url.starts_with("file://") {
        let file = PathBuf::from(crate::util::file_uri::percent_decode_lossy(
            &text::urlparse(url).path,
        ));
        return file.is_file().then(|| ArtKey::as_it_is_now(file));
    }
    if !is_web(url) {
        return None;
    }
    let file = cached_file(url, folder);
    if !file.exists() {
        return None;
    }
    touch(&file);
    Some(ArtKey::named_by_url(file))
}

fn accent_in(file: &Path) -> Accent {
    let image = fs::read(file)
        .map_err(|e| e.to_string())
        .and_then(|data| decode::decoded(&data).map_err(|e| e.to_string()));
    match image {
        Ok(image) => accent::accent_of(&image),
        Err(e) => {
            log::info!("media: can't read cover {}: {e}", file.display());
            Accent::default()
        }
    }
}

pub(super) struct ShownCover {
    pub file: Option<PathBuf>,
    pub accent: Accent,
}

pub(super) struct Covers {
    folder: PathBuf,
    fetchable: Fetchable,
    track: String,
    tried: HashSet<String>,
    accents: VecDeque<(ArtKey, Accent)>,
    working: HashSet<ArtKey>,
    jobs: JoinSet<Done>,
}

impl Covers {
    #[must_use]
    pub(super) fn new(cache: &Path, profile: Profile) -> Covers {
        Covers {
            folder: cache.join(COVERS_FOLDER),
            fetchable: Fetchable::of(profile),
            track: String::new(),
            tried: HashSet::new(),
            accents: VecDeque::new(),
            working: HashSet::new(),
            jobs: JoinSet::new(),
        }
    }

    pub(super) fn shown(&mut self, track: &str, url: &str, wanted: Wanted) -> ShownCover {
        if track != self.track {
            track.clone_into(&mut self.track);
            self.tried.clear();
        }
        let Some(key) = local_file(url, &self.folder) else {
            if wanted == Wanted::Download {
                self.download(url);
            }
            return ShownCover {
                file: None,
                accent: Accent::default(),
            };
        };
        let accent = self.accent(&key);
        ShownCover {
            file: Some(key.file),
            accent,
        }
    }

    fn download(&mut self, url: &str) {
        if !is_web(url) || !self.fetchable.allows(url) || !self.tried.insert(url.to_string()) {
            return;
        }
        let (url, file) = (url.to_string(), cached_file(url, &self.folder));
        self.jobs.spawn(async move {
            download::download(url, file).await;
            Done::Fetched
        });
    }

    fn accent(&mut self, key: &ArtKey) -> Accent {
        if let Some((_, accent)) = self.accents.iter().find(|(k, _)| k == key) {
            return accent.clone();
        }
        if self.working.insert(key.clone()) {
            let key = key.clone();
            self.jobs.spawn_blocking(move || {
                let accent = accent_in(&key.file);
                Done::Accent { key, accent }
            });
        }
        Accent::default()
    }

    pub(super) async fn finished(&mut self) {
        let Some(done) = self.jobs.join_next().await else {
            return future::pending().await;
        };
        match done {
            Ok(Done::Fetched) => {}
            Ok(Done::Accent { key, accent }) => {
                self.working.remove(&key);
                self.accents.push_front((key, accent));
                self.accents.truncate(ACCENTS_KEPT);
            }
            Err(e) => log::warn!("media: a cover job ended early: {e}"),
        }
    }
}
