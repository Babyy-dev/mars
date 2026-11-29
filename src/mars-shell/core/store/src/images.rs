use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::mem;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use std::time::Instant;

use mars_fetch::http;
use mars_fetch::http::HttpErr;
use mars_fetch::http::Request;
use mars_store_catalog::IconHash;

use crate::cached_icons;
use crate::image_queue::Failure;
use crate::image_queue::Image;
use crate::image_queue::ImageQueue;
use crate::image_queue::Waiter;

const SHOT_FOLDER: &str = "shots";
const USER_AGENT: &str = "mars-store/1.0";
const FETCH_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_ICON_BYTES: u64 = 1024 * 1024;
const MAX_SHOT_BYTES: u64 = 16 * 1024 * 1024;
const GATHER_LANDINGS_FOR: Duration = Duration::from_millis(150);
const SHOT_NAME_BYTES: usize = 16;
const MAX_EXTENSION_LEN: usize = 4;
const PART_SUFFIX: &str = ".part";

pub(crate) struct Fetched {
    pub(crate) image: Image,
    pub(crate) saved: Result<(), Failure>,
}

pub(crate) struct ShotAnswer {
    pub(crate) id: u64,
    pub(crate) path: Result<PathBuf, Failure>,
}

pub(crate) struct Images {
    root: PathBuf,
    queue: ImageQueue,
    landed: Arc<dyn Fn(Fetched) + Send + Sync>,
    stale_topics: BTreeSet<String>,
    stale_since: Option<Instant>,
}

impl Images {
    pub(crate) fn new(root: PathBuf, landed: impl Fn(Fetched) + Send + Sync + 'static) -> Images {
        Images {
            root,
            queue: ImageQueue::default(),
            landed: Arc::new(landed),
            stale_topics: BTreeSet::new(),
            stale_since: None,
        }
    }

    pub(crate) fn want_icons(&mut self, topic: &str, icons: &[IconHash]) {
        if icons.is_empty() {
            return;
        }
        for &icon in icons.iter().rev() {
            self.queue
                .ask(Image::Icon(icon), Waiter::Topic(topic.to_string()));
        }
        self.start_ready();
    }

    #[must_use]
    pub(crate) fn cached_shot(&self, url: &str) -> Option<PathBuf> {
        let path = self.path(&Image::Shot(url.to_string()));
        path.exists().then_some(path)
    }

    pub(crate) fn want_shot(&mut self, url: &str, waiter: Waiter) {
        self.queue.ask(Image::Shot(url.to_string()), waiter);
        self.start_ready();
    }

    pub(crate) fn landed(&mut self, fetched: &Fetched) -> Vec<ShotAnswer> {
        let waiters = self.queue.finished(&fetched.image, fetched.saved);
        let path = self.path(&fetched.image);
        let mut answers = Vec::new();
        for waiter in waiters {
            match waiter {
                Waiter::Topic(name) if fetched.saved.is_ok() => {
                    self.stale_topics.insert(name);
                }
                Waiter::Topic(_) => {}
                Waiter::Call { id, .. } => answers.push(ShotAnswer {
                    id,
                    path: fetched.saved.map(|()| path.clone()),
                }),
            }
        }
        if !self.stale_topics.is_empty() {
            self.stale_since.get_or_insert_with(Instant::now);
        }
        self.start_ready();
        answers
    }

    pub(crate) fn forget(&mut self, topic: &str) -> Vec<u64> {
        self.stale_topics.remove(topic);
        self.queue.forget(topic)
    }

    #[must_use]
    pub(crate) fn republish_in(&self) -> Option<Duration> {
        let since = self.stale_since?;
        if self.queue.is_idle() {
            return Some(Duration::ZERO);
        }
        Some(GATHER_LANDINGS_FOR.saturating_sub(since.elapsed()))
    }

    pub(crate) fn take_stale_topics(&mut self) -> BTreeSet<String> {
        self.stale_since = None;
        mem::take(&mut self.stale_topics)
    }

    fn path(&self, image: &Image) -> PathBuf {
        match image {
            Image::Icon(icon) => cached_icons::icon_path(&self.root, *icon),
            Image::Shot(url) => self.root.join(SHOT_FOLDER).join(shot_file_name(url)),
        }
    }

    fn start_ready(&mut self) {
        while let Some(image) = self.queue.next_to_start() {
            let path = self.path(&image);
            let landed = Arc::clone(&self.landed);
            let fetching = image.clone();
            let spawned = thread::Builder::new()
                .name("image".to_string())
                .spawn(move || {
                    let saved = fetched_into(&path, &fetching);
                    landed(Fetched {
                        image: fetching,
                        saved,
                    });
                });
            if let Err(error) = spawned {
                log::warn!("starting a fetch of {}: {error}", image.url());
                (self.landed)(Fetched {
                    image,
                    saved: Err(Failure::Unreachable),
                });
            }
        }
    }
}

fn fetched_into(path: &Path, image: &Image) -> Result<(), Failure> {
    let url = image.url();
    let max_bytes = match image {
        Image::Icon(_) => MAX_ICON_BYTES,
        Image::Shot(_) => MAX_SHOT_BYTES,
    };
    let body = Request::new(&url, USER_AGENT)
        .https_only()
        .within(FETCH_TIMEOUT)
        .up_to(max_bytes)
        .get()
        .map_err(|error| {
            log::info!("fetching {url}: {error}");
            match error {
                HttpErr::Offline(_) => Failure::Unreachable,
                HttpErr::Status(_) | HttpErr::TooLarge(_) | HttpErr::Broken(_) => Failure::Refused,
            }
        })?;
    written(path, &body).map_err(|error| {
        log::warn!("saving {}: {error}", path.display());
        Failure::Unreachable
    })
}

fn written(path: &Path, body: &[u8]) -> io::Result<()> {
    let mut part = path.as_os_str().to_owned();
    part.push(PART_SUFFIX);
    let part = PathBuf::from(part);
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(&part, body)?;
    fs::rename(&part, path).inspect_err(|_| {
        fs::remove_file(&part).ok();
    })
}

#[must_use]
fn shot_file_name(url: &str) -> String {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(url.as_bytes());
    let name = http::hex(&digest[..SHOT_NAME_BYTES]);
    match extension(url) {
        Some(extension) => format!("{name}.{extension}"),
        None => name,
    }
}

fn extension(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next()?;
    let (_, extension) = path.rsplit('/').next()?.rsplit_once('.')?;
    let fits = (1..=MAX_EXTENSION_LEN).contains(&extension.len())
        && extension.bytes().all(|byte| byte.is_ascii_alphanumeric());
    fits.then(|| extension.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shot_is_named_by_its_url_and_keeps_its_extension() {
        let name = shot_file_name("https://dl.flathub.org/media/a/b/shot.PNG?size=large");
        let (hash, extension) = name.split_once('.').unwrap();
        assert_eq!(hash.len(), SHOT_NAME_BYTES * 2);
        assert_eq!(extension, "png");
        assert_eq!(
            name,
            shot_file_name("https://dl.flathub.org/media/a/b/shot.PNG?size=large")
        );
        assert_ne!(
            name,
            shot_file_name("https://dl.flathub.org/media/a/b/other.PNG")
        );
    }

    #[test]
    fn a_shot_without_a_plain_extension_gets_none() {
        for url in [
            "https://example.org/shot",
            "https://example.org/v1.2/shot",
            "https://example.org/shot.long-name",
        ] {
            assert_eq!(shot_file_name(url).len(), SHOT_NAME_BYTES * 2, "{url}");
        }
    }

    #[test]
    fn shots_land_under_shots_beside_icons() {
        let images = Images::new(PathBuf::from("/cache/mars/store/images"), drop);
        let url = "https://example.org/shot.jpg";
        assert_eq!(
            images.path(&Image::Shot(url.to_string())),
            PathBuf::from(format!(
                "/cache/mars/store/images/shots/{}",
                shot_file_name(url)
            ))
        );
    }
}
