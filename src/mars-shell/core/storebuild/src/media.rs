use std::collections::BTreeMap;
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use mars_fetch::http::HttpErr;
use mars_fetch::http::Request;
use mars_store_catalog::Brand;
use mars_store_catalog::IconHash;

use crate::blurhash;
use crate::content::AppContent;
use crate::content::IconSource;
use crate::logo_colour::logo_brand;
use crate::picture::Picture;
use crate::picture::PictureError;

const SHOT_CACHE: &str = "screenshots.tsv";
const ICON_CACHE: &str = "icons.tsv";
const ICON_FOLDER: &str = "icons";
const WORKERS: usize = 8;
const IMAGE_MAX_BYTES: u64 = 16 * 1024 * 1024;
const IMAGE_MAX_TIME: Duration = Duration::from_secs(30);
const HASH_SIDE: usize = 32;
const ICON_SIDE: usize = 128;
const GONE_STATUSES: [u16; 2] = [404, 410];
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

#[derive(Clone, PartialEq, Eq, Debug)]
struct Hashed {
    width: u32,
    height: u32,
    blurhash: String,
}

enum Fetched {
    Hashed(Hashed),
    Gone,
    Failed,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct GoneShot {
    pub(crate) app: String,
    pub(crate) url: String,
}

struct Rendered {
    hash: IconHash,
    url: Option<String>,
    logo_brand: Option<Brand>,
}

impl Rendered {
    fn of_png(png: &[u8], url: Option<String>) -> Rendered {
        Rendered {
            hash: IconHash::of_png(png),
            url,
            logo_brand: Picture::decoded(png).ok().as_ref().and_then(logo_brand),
        }
    }
}

pub(crate) struct Media {
    cache: PathBuf,
    shots: BTreeMap<String, Hashed>,
    icons: BTreeMap<String, String>,
}

impl Media {
    pub(crate) fn load(cache: &Path) -> Media {
        let rows = |file: &str| -> Vec<Vec<String>> {
            let text = fs::read_to_string(cache.join(file)).unwrap_or_default();
            text.lines()
                .map(|line| line.split('\t').map(str::to_owned).collect())
                .collect()
        };
        let shots = rows(SHOT_CACHE)
            .into_iter()
            .filter_map(|row| match <[String; 4]>::try_from(row) {
                Ok([url, width, height, blurhash]) => Some((
                    url,
                    Hashed {
                        width: width.parse().ok()?,
                        height: height.parse().ok()?,
                        blurhash,
                    },
                )),
                Err(_) => None,
            })
            .collect();
        let icons = rows(ICON_CACHE)
            .into_iter()
            .filter_map(|row| <[String; 2]>::try_from(row).ok())
            .map(|[url, file]| (url, file))
            .collect();
        Media {
            cache: cache.to_owned(),
            shots,
            icons,
        }
    }

    pub(crate) fn fill(
        &mut self,
        apps: &mut [AppContent<'_>],
        arch_icons: &BTreeMap<String, Vec<u8>>,
    ) -> io::Result<Vec<GoneShot>> {
        let gone = self.hash_shots(apps);
        self.render_icons(apps, arch_icons)?;
        Ok(gone)
    }

    fn icon_folder(&self) -> PathBuf {
        self.cache.join(ICON_FOLDER)
    }

    fn hash_shots(&mut self, apps: &mut [AppContent<'_>]) -> Vec<GoneShot> {
        let wanted: HashSet<&str> = apps
            .iter()
            .flat_map(|app| &app.screenshots)
            .map(|shot| shot.hash_from)
            .filter(|url| !self.shots.contains_key(*url))
            .collect();
        let wanted: Vec<String> = wanted.into_iter().map(str::to_owned).collect();
        let fetched = in_parallel(&wanted, |url| fetched_shot(url));
        let mut gone = HashSet::new();
        for (url, result) in wanted.into_iter().zip(fetched) {
            match result {
                Fetched::Hashed(hashed) => {
                    self.shots.insert(url, hashed);
                }
                Fetched::Gone => {
                    gone.insert(url);
                }
                Fetched::Failed => {}
            }
        }
        let mut report = Vec::new();
        for app in apps.iter_mut() {
            let id = &app.id;
            app.screenshots.retain_mut(|shot| {
                if gone.contains(shot.hash_from) {
                    report.push(GoneShot {
                        app: id.clone(),
                        url: shot.hash_from.to_owned(),
                    });
                    return false;
                }
                if let Some(hashed) = self.shots.get(shot.hash_from) {
                    hashed.blurhash.clone_into(&mut shot.blurhash);
                    if shot.width == 0 && shot.url == shot.hash_from {
                        shot.width = hashed.width;
                        shot.height = hashed.height;
                    }
                }
                true
            });
        }
        report
    }

    fn render_icons(
        &mut self,
        apps: &mut [AppContent<'_>],
        arch_icons: &BTreeMap<String, Vec<u8>>,
    ) -> io::Result<()> {
        fs::create_dir_all(self.icon_folder())?;
        let sources: Vec<Option<IconSource<'_>>> = apps.iter().map(|app| app.icon_source).collect();
        let rendered = in_parallel(&sources, |source| {
            source.and_then(|source| self.rendered(source, arch_icons))
        });
        for (app, rendered) in apps.iter_mut().zip(rendered) {
            let Some(rendered) = rendered else {
                continue;
            };
            app.icon = Some(rendered.hash);
            app.brand = app.brand.or(rendered.logo_brand);
            if let Some(url) = rendered.url {
                self.icons.insert(url, rendered.hash.file_name());
            }
        }
        Ok(())
    }

    fn rendered(
        &self,
        source: IconSource<'_>,
        arch_icons: &BTreeMap<String, Vec<u8>>,
    ) -> Option<Rendered> {
        match source {
            IconSource::Url(url) => {
                if let Some(file) = self.icons.get(url)
                    && let Ok(png) = fs::read(self.icon_folder().join(file))
                {
                    return Some(Rendered::of_png(&png, Some(url.to_owned())));
                }
                let bytes = match image_bytes(url) {
                    Ok(bytes) => bytes,
                    Err(error) => {
                        log::warn!("icon {url}: {error}");
                        return None;
                    }
                };
                self.stored_icon(&bytes, url, Some(url.to_owned()))
            }
            IconSource::Arch(name) => self.stored_icon(arch_icons.get(name)?, name, None),
            IconSource::Png(bytes) => self.stored_icon(bytes, "from an AUR snapshot", None),
        }
    }

    fn stored_icon(&self, bytes: &[u8], label: &str, url: Option<String>) -> Option<Rendered> {
        let png = match icon_png(bytes) {
            Ok(png) => png,
            Err(error) => {
                log::warn!("icon {label}: {error}");
                return None;
            }
        };
        let rendered = Rendered::of_png(&png, url);
        let path = self.icon_folder().join(rendered.hash.file_name());
        if !path.exists()
            && let Err(error) = fs::write(&path, &png)
        {
            log::warn!("saving icon {label} to {}: {error}", path.display());
            return None;
        }
        Some(rendered)
    }

    pub(crate) fn save(&self, apps: &[AppContent<'_>]) -> io::Result<()> {
        let used_shots: HashSet<&str> = apps
            .iter()
            .flat_map(|app| &app.screenshots)
            .map(|shot| shot.hash_from)
            .collect();
        let mut shots = String::new();
        for (url, hashed) in &self.shots {
            if used_shots.contains(url.as_str()) {
                let row = format!(
                    "{url}\t{}\t{}\t{}\n",
                    hashed.width, hashed.height, hashed.blurhash
                );
                shots.push_str(&row);
            }
        }
        fs::write(self.cache.join(SHOT_CACHE), shots)?;
        let used_files: HashSet<String> = apps
            .iter()
            .filter_map(|app| app.icon)
            .map(IconHash::file_name)
            .collect();
        let mut icons = String::new();
        for (url, file) in &self.icons {
            if used_files.contains(file) {
                icons.push_str(url);
                icons.push('\t');
                icons.push_str(file);
                icons.push('\n');
            }
        }
        fs::write(self.cache.join(ICON_CACHE), icons)?;
        for entry in fs::read_dir(self.icon_folder())? {
            let entry = entry?;
            if !used_files.contains(entry.file_name().to_string_lossy().as_ref()) {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    }

    pub(crate) fn publish(&self, apps: &[AppContent<'_>], out: &Path) -> io::Result<()> {
        let folder = out.join(ICON_FOLDER);
        fs::create_dir_all(&folder)?;
        let used: HashSet<IconHash> = apps.iter().filter_map(|app| app.icon).collect();
        for hash in used {
            let file = hash.file_name();
            fs::copy(self.icon_folder().join(&file), folder.join(&file))?;
        }
        Ok(())
    }
}

fn image_bytes(url: &str) -> Result<Vec<u8>, HttpErr> {
    Request::new(url, crate::AGENT)
        .https_only()
        .within(IMAGE_MAX_TIME)
        .up_to(IMAGE_MAX_BYTES)
        .get()
}

fn fetched_shot(url: &str) -> Fetched {
    let bytes = match image_bytes(url) {
        Ok(bytes) => bytes,
        Err(HttpErr::Status(status)) if GONE_STATUSES.contains(&status) => return Fetched::Gone,
        Err(error) => {
            log::warn!("screenshot {url}: {error}");
            return Fetched::Failed;
        }
    };
    match Picture::decoded(&bytes) {
        Ok(picture) => Fetched::Hashed(Hashed {
            width: u32::try_from(picture.width).unwrap_or(0),
            height: u32::try_from(picture.height).unwrap_or(0),
            blurhash: blurhash::blurhash(&picture.shrunk(HASH_SIDE)),
        }),
        Err(error) => {
            log::warn!("screenshot {url}: {error}");
            Fetched::Hashed(Hashed {
                width: 0,
                height: 0,
                blurhash: String::new(),
            })
        }
    }
}

fn icon_png(bytes: &[u8]) -> Result<Vec<u8>, PictureError> {
    let picture = Picture::decoded(bytes)?;
    if bytes.starts_with(PNG_SIGNATURE) && picture.width == ICON_SIDE && picture.height == ICON_SIDE
    {
        return Ok(bytes.to_vec());
    }
    picture.fitted(ICON_SIDE).png()
}

fn in_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let chunk = items.len().div_ceil(WORKERS).max(1);
    let work = &work;
    thread::scope(|scope| {
        let workers: Vec<_> = items
            .chunks(chunk)
            .map(|part| scope.spawn(move || part.iter().map(work).collect::<Vec<R>>()))
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("a media worker does not panic"))
            .collect()
    })
}
