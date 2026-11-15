use std::collections::BTreeMap;
use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::process::Stdio;
use std::sync::Arc;
use tokio::fs;

use serde_json::Value;
use serde_json::json;
use tokio::sync::Semaphore;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

use super::child;
use super::data::Asked;
use super::data::Data;
use super::data::Item;
use super::data::Kitchen;
use super::data::State;
use super::data::sticker_file_name;
use super::data::without_variation_selectors;
use super::paths;
use crate::mailbox::CmdError;
use crate::module::Ctx;
use crate::options::Profile;
use crate::util::send_if_listening;

const KITCHEN_IMAGE_URL: &str = "https://www.gstatic.com/android/keyboard/emojikitchen/{}.png";
const KITCHEN_IMAGE_URL_VARIABLE: &str = "MARS_CORE_KITCHEN_IMG";
const DOWNLOADS_AT_ONCE: usize = 6;
const CURL_ARGS: [&str; 6] = ["-fsSL", "--connect-timeout", "8", "--max-time", "30", "-o"];

fn send_if_listening_once(waiter: oneshot::Sender<Option<PathBuf>>, file: Option<PathBuf>) {
    if waiter.send(file).is_err() {
        log::debug!("emoji: a sticker arrived for nobody");
    }
}

pub(super) struct Fetched {
    pub id: String,
    pub file: Option<PathBuf>,
}

struct OpenMixes {
    base: Option<usize>,
    rows: Vec<Value>,
}

struct UrlTemplate {
    before_id: String,
    after_id: String,
}

impl UrlTemplate {
    fn parse(template: &str) -> Option<UrlTemplate> {
        let (before_id, after_id) = template.split_once("{}")?;
        Some(UrlTemplate {
            before_id: before_id.to_string(),
            after_id: after_id.to_string(),
        })
    }

    fn of_profile(profile: Profile) -> UrlTemplate {
        let from_test = match profile {
            Profile::Test => std::env::var(KITCHEN_IMAGE_URL_VARIABLE).ok(),
            Profile::Live | Profile::Dev => None,
        };
        from_test
            .as_deref()
            .and_then(UrlTemplate::parse)
            .or_else(|| UrlTemplate::parse(KITCHEN_IMAGE_URL))
            .expect("the built-in sticker URL has an id placeholder")
    }

    fn url(&self, id: &str) -> String {
        format!("{}{id}{}", self.before_id, self.after_id)
    }
}

#[cfg(test)]
#[must_use]
pub(super) fn sticker_url(id: &str) -> String {
    UrlTemplate::parse(KITCHEN_IMAGE_URL)
        .expect("the built-in sticker URL has an id placeholder")
        .url(id)
}

#[must_use]
pub(super) fn mixes_topic_base(data: &Data, topic: &str) -> Option<usize> {
    let (_, args) = mars_core_proto::topic::split(topic)?;
    let glyph = args.first()?;
    data.by_base
        .get(glyph)
        .or_else(|| data.by_bare_base.get(&without_variation_selectors(glyph)))
        .copied()
}

#[must_use]
pub(super) fn mix_rows(data: &Data, state: &State, kitchen: &Kitchen, base: usize) -> Vec<Value> {
    let dir = paths::sticker_dir();
    let asked = Asked {
        tab: "kitchen",
        terms: &[],
        kitchen: Some(kitchen),
        base: Some(base),
    };
    let base_name = &data.emoji[base].name;
    let mut rows = Vec::new();
    for section in data.sections(&asked, state, 0.0) {
        for item in section.items {
            let Item::Mix { partner, path } = item else {
                continue;
            };
            let partner = &data.emoji[partner];
            let mut row = json!({"id": path, "partner": partner.base,
                                 "name": format!("{base_name} + {}", partner.name)});
            let file = dir.join(sticker_file_name(&path));
            if file.is_file() {
                row["path"] = json!(file.to_string_lossy());
            }
            rows.push(row);
        }
    }
    rows
}

async fn remove_partial_if_any(partial: &Path) {
    fs::remove_file(partial).await.ok();
}

async fn curl_succeeded(url: &str, into: &Path) -> bool {
    let mut curl = Command::new("curl");
    curl.args(CURL_ARGS)
        .arg(into)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    child::stop_with_core(&mut curl);
    match tokio::process::Command::from(curl)
        .kill_on_drop(true)
        .status()
        .await
    {
        Ok(status) => status.success(),
        Err(error) => {
            log::warn!("curl: {error}");
            false
        }
    }
}

async fn download(url: &str, file: &Path) -> bool {
    if let Some(dir) = file.parent()
        && fs::create_dir_all(dir).await.is_err()
    {
        return false;
    }
    let partial = file.with_extension("tmp");
    let downloaded =
        curl_succeeded(url, &partial).await && fs::rename(&partial, file).await.is_ok();
    if !downloaded {
        remove_partial_if_any(&partial).await;
    }
    downloaded
}

pub(super) type StickerFile = oneshot::Receiver<Option<PathBuf>>;

pub(super) struct Stickers {
    open: BTreeMap<String, OpenMixes>,
    last_closed: Option<OpenMixes>,
    waiting: HashMap<String, Vec<oneshot::Sender<Option<PathBuf>>>>,
    download_slots: Arc<Semaphore>,
    url_template: UrlTemplate,
    fetched: UnboundedSender<Fetched>,
}

impl Stickers {
    #[must_use]
    pub(super) fn new(profile: Profile, fetched: UnboundedSender<Fetched>) -> Stickers {
        Stickers {
            open: BTreeMap::new(),
            last_closed: None,
            waiting: HashMap::new(),
            download_slots: Arc::new(Semaphore::new(DOWNLOADS_AT_ONCE)),
            url_template: UrlTemplate::of_profile(profile),
            fetched,
        }
    }

    pub(super) fn open(&mut self, topic: String, base: Option<usize>, rows: Vec<Value>) {
        self.open.insert(topic, OpenMixes { base, rows });
    }

    pub(super) fn close(&mut self, topic: &str) {
        if let Some(closed) = self.open.remove(topic) {
            self.last_closed = Some(closed);
        }
    }

    pub(super) fn publish(&mut self, ctx: &Ctx, data: &Data, state: &State, kitchen: &Kitchen) {
        for (topic, mixes) in &mut self.open {
            let Some(base) = mixes.base else { continue };
            mixes.rows = mix_rows(data, state, kitchen, base);
            ctx.list(topic, mixes.rows.clone());
        }
    }

    fn is_listed(&self, id: &str) -> bool {
        self.open
            .values()
            .chain(&self.last_closed)
            .any(|mixes| mixes.rows.iter().any(|row| row["id"] == id))
    }

    pub(super) fn file(&mut self, ctx: &Ctx, id: String) -> Result<StickerFile, CmdError> {
        if !self.is_listed(&id) {
            return Err(CmdError::not_found(format!(
                "no sticker {id} in an open emoji.mixes"
            )));
        }
        let (found, file_found) = oneshot::channel();
        let file = paths::sticker_dir().join(sticker_file_name(&id));
        if file.is_file() {
            send_if_listening_once(found, Some(file));
            return Ok(file_found);
        }
        let already_downloading = self.waiting.contains_key(&id);
        self.waiting.entry(id.clone()).or_default().push(found);
        if already_downloading {
            return Ok(file_found);
        }
        let url = self.url_template.url(&id);
        let slots = Arc::clone(&self.download_slots);
        let fetched = self.fetched.clone();
        ctx.spawn(async move {
            let _slot = slots.acquire_owned().await;
            let file = download(&url, &file).await.then_some(file);
            send_if_listening(&fetched, Fetched { id, file });
        });
        Ok(file_found)
    }

    pub(super) fn fetched(&mut self, ctx: &Ctx, done: &Fetched) {
        if let Some(file) = &done.file {
            self.show_file(ctx, &done.id, file);
        }
        for waiter in self.waiting.remove(&done.id).unwrap_or_default() {
            send_if_listening_once(waiter, done.file.clone());
        }
    }

    fn show_file(&mut self, ctx: &Ctx, id: &str, file: &Path) {
        for (topic, mixes) in &mut self.open {
            let mut changed = false;
            for row in mixes.rows.iter_mut().filter(|row| row["id"] == id) {
                row["path"] = json!(file.to_string_lossy());
                changed = true;
            }
            if changed {
                ctx.list(topic, mixes.rows.clone());
            }
        }
    }
}
