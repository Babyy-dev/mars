use std::collections::HashMap;
use std::fs;
use std::io;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::{Mutex, watch};
use tokio::time::Instant;

use crate::mailbox::CmdError;
use crate::util::xdg;
use mars_fetch::github;
use mars_fetch::http::{self, HttpErr};
use mars_wallpaper_collections::{BlobSha, Collection, Tree};

const BROWSED_NO_OLDER_THAN: Duration = Duration::from_hours(1);
const PICKED_FROM_NO_OLDER_THAN: Duration = Duration::from_hours(7 * 24);
const ASKED_AGAIN_AFTER: Duration = Duration::from_mins(5);
const MISSING: u16 = 404;
const SERVER_TROUBLE: RangeInclusive<u16> = 500..=599;
const SHAS_KEPT_FOR: Duration = Duration::from_secs(30);
const LISTINGS_FOLDER: &str = "mars/wallpapers";
const REPOS_FOLDER: &str = "repos";
const OLD_LISTING_EXTENSIONS: [&str; 2] = ["json", "tmp"];

#[derive(Serialize, Deserialize)]
pub(super) struct RepoPicture {
    pub(super) path: String,
    pub(super) url: String,
    pub(super) bytes: Option<u64>,
    pub(super) sha: Option<BlobSha>,
}

impl RepoPicture {
    #[must_use]
    pub(super) fn all_in(tree: &Tree, collection: &Collection) -> Vec<RepoPicture> {
        tree.repo_pictures(collection)
            .map(|picture| RepoPicture {
                path: picture.path.to_owned(),
                url: picture.url,
                bytes: picture.bytes,
                sha: picture.sha,
            })
            .collect()
    }
}

struct Listing {
    pictures: Vec<RepoPicture>,
    github_answered: bool,
}

#[derive(Default)]
struct Fetch {
    unanswered_at: Option<Instant>,
}

impl Fetch {
    #[must_use]
    fn would_go_unanswered(&self) -> bool {
        self.unanswered_at
            .is_some_and(|at| at.elapsed() < ASKED_AGAIN_AFTER)
    }
}

pub(super) struct RepoListings {
    fetches: Mutex<HashMap<String, Arc<Mutex<Fetch>>>>,
    shas_of_repo: Mutex<HashMap<String, HashMap<String, BlobSha>>>,
    forget_shas_at: watch::Sender<Option<Instant>>,
}

#[derive(Debug, Error)]
enum ListingError {
    #[error("GitHub is busy. Try again later.")]
    Refused,
    #[error("No collection {0}")]
    Missing(String),
    #[error("GitHub answered {0}")]
    Status(u16),
    #[error("GitHub's answer was too large")]
    TooLarge,
    #[error("Offline")]
    Offline,
    #[error("GitHub's answer: {0}")]
    Unreadable(serde_json::Error),
}

#[derive(Clone, Copy)]
enum Age {
    Within(Duration),
    Any,
}

impl ListingError {
    #[must_use]
    fn of_github(error: HttpErr, repo: &str) -> ListingError {
        match error {
            HttpErr::Status(code) if github::REFUSED.contains(&code) => ListingError::Refused,
            HttpErr::Status(MISSING) => ListingError::Missing(repo.to_owned()),
            HttpErr::Status(code) => ListingError::Status(code),
            HttpErr::TooLarge(_) => ListingError::TooLarge,
            HttpErr::Offline(why) | HttpErr::Broken(why) => {
                log::info!("{repo}: {why}");
                ListingError::Offline
            }
        }
    }

    #[must_use]
    fn may_answer_from_stale(&self) -> bool {
        match self {
            ListingError::Refused | ListingError::Offline => true,
            ListingError::Status(code) => SERVER_TROUBLE.contains(code),
            ListingError::Missing(_) | ListingError::TooLarge | ListingError::Unreadable(_) => {
                false
            }
        }
    }
}

impl From<ListingError> for CmdError {
    fn from(error: ListingError) -> CmdError {
        let msg = error.to_string();
        match error {
            ListingError::Missing(_) => CmdError::not_found(msg),
            ListingError::Offline => CmdError::unavailable(msg),
            ListingError::Refused
            | ListingError::Status(_)
            | ListingError::TooLarge
            | ListingError::Unreadable(_) => CmdError::new("failed", msg),
        }
    }
}

#[must_use]
fn listings_dir() -> PathBuf {
    xdg::cache().join(LISTINGS_FOLDER)
}

#[must_use]
fn cache_file(repo: &str) -> PathBuf {
    listings_dir()
        .join(REPOS_FOLDER)
        .join(format!("{}.json", repo.replace('/', "__")))
}

fn cached(file: &Path, age: Age) -> Option<Vec<RepoPicture>> {
    let modified = fs::metadata(file).and_then(|meta| meta.modified()).ok()?;
    let file_age = SystemTime::now()
        .duration_since(modified)
        .unwrap_or_default();
    if matches!(age, Age::Within(no_older_than) if file_age > no_older_than) {
        return None;
    }
    let text = fs::read(file).ok()?;
    serde_json::from_slice(&text)
        .inspect_err(|error| log::info!("{}: {error}, taken as not kept", file.display()))
        .ok()
}

fn kept(file: &Path, pictures: &[RepoPicture]) {
    let Some(folder) = file.parent() else { return };
    let temporary = file.with_extension("json.tmp");
    let written = serde_json::to_vec(pictures)
        .map_err(io::Error::from)
        .and_then(|text| {
            fs::create_dir_all(folder)?;
            fs::write(&temporary, text)?;
            fs::rename(&temporary, file)
        });
    if let Err(error) = written {
        log::warn!("{}: {error}", file.display());
    }
}

pub(super) fn old_collection_listings_removed() {
    let Ok(entries) = fs::read_dir(listings_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_old_listing = path
            .extension()
            .is_some_and(|extension| OLD_LISTING_EXTENSIONS.iter().any(|old| extension == *old));
        if is_old_listing
            && path.is_file()
            && let Err(error) = fs::remove_file(&path)
        {
            log::debug!("{}: {error}", path.display());
        }
    }
}

fn fetched(collection: &Collection) -> Result<Vec<RepoPicture>, ListingError> {
    let repo = collection.repo();
    let url = mars_wallpaper_collections::trees_url(repo);
    let answer = github::get(http::from_env().as_ref(), &url)
        .map_err(|error| ListingError::of_github(error, repo))?;
    let tree: Tree = serde_json::from_slice(&answer).map_err(ListingError::Unreadable)?;
    if tree.truncated {
        log::warn!("{repo}: GitHub sent only part of the listing, the rest isn't offered");
    }
    Ok(RepoPicture::all_in(&tree, collection))
}

fn listed_now(collection: &Collection, file: &Path) -> Result<Listing, ListingError> {
    match fetched(collection) {
        Ok(pictures) => {
            kept(file, &pictures);
            Ok(Listing {
                pictures,
                github_answered: true,
            })
        }
        Err(error) if error.may_answer_from_stale() => {
            let stale = cached(file, Age::Any).ok_or(error)?;
            log::info!(
                "{}: GitHub can't be asked, kept listing used",
                collection.repo()
            );
            Ok(Listing {
                pictures: stale,
                github_answered: false,
            })
        }
        Err(error) => Err(error),
    }
}

async fn off_the_runtime<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, CmdError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| CmdError::new("internal", error.to_string()))
}

#[must_use]
fn shas_of_urls(pictures: &[RepoPicture]) -> HashMap<String, BlobSha> {
    pictures
        .iter()
        .filter_map(|picture| Some((picture.url.clone(), picture.sha.clone()?)))
        .collect()
}

#[must_use]
fn repo_of(url: &str) -> Option<Collection> {
    mars_wallpaper_collections::repo_file_of_url(url)?
        .repo
        .parse()
        .ok()
}

impl Default for RepoListings {
    fn default() -> RepoListings {
        RepoListings {
            fetches: Mutex::default(),
            shas_of_repo: Mutex::default(),
            forget_shas_at: watch::Sender::new(None),
        }
    }
}

impl RepoListings {
    pub(super) async fn pictures_to_browse(
        &self,
        collection: &Collection,
    ) -> Result<Vec<RepoPicture>, CmdError> {
        self.pictures(collection, BROWSED_NO_OLDER_THAN).await
    }

    pub(super) async fn pictures_to_pick_from(
        &self,
        collection: &Collection,
    ) -> Result<Vec<RepoPicture>, CmdError> {
        self.pictures(collection, PICKED_FROM_NO_OLDER_THAN).await
    }

    async fn pictures(
        &self,
        collection: &Collection,
        no_older_than: Duration,
    ) -> Result<Vec<RepoPicture>, CmdError> {
        let file = cache_file(collection.repo());
        let kept = |age: Age| {
            let file = file.clone();
            off_the_runtime(move || cached(&file, age))
        };
        if let Some(pictures) = kept(Age::Within(no_older_than)).await? {
            return Ok(pictures);
        }
        let fetch = self.fetch_of(collection.repo()).await;
        let mut one_fetch_at_a_time = fetch.lock().await;
        if let Some(pictures) = kept(Age::Within(no_older_than)).await? {
            return Ok(pictures);
        }
        if one_fetch_at_a_time.would_go_unanswered()
            && let Some(pictures) = kept(Age::Any).await?
        {
            return Ok(pictures);
        }
        let asked = collection.clone();
        let listing = off_the_runtime(move || listed_now(&asked, &file)).await??;
        one_fetch_at_a_time.unanswered_at = (!listing.github_answered).then(Instant::now);
        self.shas_replaced(collection.repo(), &listing.pictures)
            .await;
        Ok(listing.pictures)
    }

    async fn shas_replaced(&self, repo: &str, pictures: &[RepoPicture]) {
        let mut shas_of_repo = self.shas_of_repo.lock().await;
        if let Some(shas) = shas_of_repo.get_mut(repo) {
            *shas = shas_of_urls(pictures);
        }
    }

    pub(super) async fn sha_of(&self, url: &str) -> Result<Option<BlobSha>, CmdError> {
        let Some(repo) = repo_of(url) else {
            return Ok(None);
        };
        let mut shas_of_repo = self.shas_of_repo.lock().await;
        self.forget_shas_at
            .send_replace(Some(Instant::now() + SHAS_KEPT_FOR));
        if let Some(shas) = shas_of_repo.get(repo.repo()) {
            return Ok(shas.get(url).cloned());
        }
        let file = cache_file(repo.repo());
        let kept = off_the_runtime(move || cached(&file, Age::Any)).await?;
        let shas = kept.as_deref().map(shas_of_urls).unwrap_or_default();
        let sha = shas.get(url).cloned();
        shas_of_repo.insert(repo.repo().to_owned(), shas);
        Ok(sha)
    }

    #[must_use]
    pub(super) fn forget_shas_at(&self) -> Option<Instant> {
        *self.forget_shas_at.borrow()
    }

    pub(super) async fn shas_forgotten(&self) {
        let mut shas_of_repo = self.shas_of_repo.lock().await;
        let due = self
            .forget_shas_at()
            .is_some_and(|forget_at| forget_at <= Instant::now());
        if due {
            *shas_of_repo = HashMap::new();
            self.forget_shas_at.send_replace(None);
        }
    }

    async fn fetch_of(&self, repo: &str) -> Arc<Mutex<Fetch>> {
        let mut fetches = self.fetches.lock().await;
        Arc::clone(fetches.entry(repo.to_owned()).or_default())
    }
}
