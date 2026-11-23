use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::filter::RowFilter;
use super::index::{Index, IndexError, SessionBus};
use super::listing::Readers;
use super::mime::MimeDb;
use super::recent::Found;
use super::special::SpecialDirs;
use super::thumbs::ThumbnailCache;
use crate::hub::Hub;
use crate::util::jobs::StopFlag;

pub(super) const MOST_RESULTS: usize = 200;
const MOST_ENTRIES_READ: usize = 20_000;
const LONGEST_WALK: Duration = Duration::from_secs(2);
const PUBLISH_EVERY: Duration = Duration::from_millis(100);

pub(super) struct Search {
    pub topic: String,
    pub root: PathBuf,
    pub query: String,
    pub hidden_shown: bool,
    pub filter: RowFilter,
    pub mime: Arc<MimeDb>,
    pub hub: Hub,
    pub bus: SessionBus,
}

#[must_use]
pub(super) fn ordered_rows(found: &mut [Found], filter: &RowFilter, mime: &MimeDb) -> Vec<Value> {
    found.sort_by(|a, b| {
        b.entry
            .is_folder()
            .cmp(&a.entry.is_folder())
            .then_with(|| b.entry.modified.cmp(&a.entry.modified))
    });
    let special = SpecialDirs::read();
    found
        .iter()
        .map(|found| {
            let mut row = found.row(filter, mime);
            special.mark(&mut row);
            row
        })
        .collect()
}

struct Progress {
    started: Instant,
    read: usize,
    found: Vec<Found>,
    queue: VecDeque<PathBuf>,
}

enum Step {
    Went,
    Capped,
    Stopped,
}

impl Search {
    pub(super) async fn run(self, stop: StopFlag) {
        let searching = match self.files_from_index().await {
            Ok(paths) => tokio::task::spawn_blocking(move || self.publish_found(&paths, &stop)),
            Err(why) => {
                log::debug!("files: searching {} by walking: {why}", self.root.display());
                tokio::task::spawn_blocking(move || self.walk(&stop))
            }
        };
        if let Err(error) = searching.await {
            log::warn!("files: search failed: {error}");
        }
    }

    async fn files_from_index(&self) -> Result<Vec<PathBuf>, IndexError> {
        let index = Index::on_bus(&self.bus).await?;
        index.covers(&self.root).await?;
        index.files_named(&self.root, &self.query).await
    }

    fn publish_found(&self, paths: &[PathBuf], stop: &StopFlag) {
        let thumbs = ThumbnailCache::shared();
        let readers = Readers {
            mime: &self.mime,
            thumbs: &thumbs,
        };
        let mut found: Vec<Found> = paths
            .iter()
            .take_while(|_| !stop.is_set())
            .filter(|path| self.hidden_shown || !self.below_a_hidden_name(path))
            .filter_map(|path| {
                let folder = path.parent()?;
                let name = path.file_name()?.to_str()?;
                let entry = readers.entry(folder, name).ok()?;
                Some(Found {
                    folder: folder.to_path_buf(),
                    entry,
                })
            })
            .collect();
        let rows = ordered_rows(&mut found, &self.filter, &self.mime);
        if !stop.is_set() {
            self.hub.set_list(&self.topic, rows);
        }
    }

    fn below_a_hidden_name(&self, path: &Path) -> bool {
        path.strip_prefix(&self.root).is_ok_and(|below| {
            below
                .iter()
                .any(|name| name.as_encoded_bytes().starts_with(b"."))
        })
    }

    fn walk(self, stop: &StopFlag) {
        let thumbs = ThumbnailCache::shared();
        let readers = Readers {
            mime: &self.mime,
            thumbs: &thumbs,
        };
        let mut progress = Progress {
            started: Instant::now(),
            read: 0,
            found: Vec::new(),
            queue: VecDeque::from([self.root.clone()]),
        };
        let mut published_at = progress.started;
        let mut capped = false;
        while let Some(folder) = progress.queue.pop_front() {
            match self.walk_folder(&folder, &readers, &mut progress, stop) {
                Step::Went => {}
                Step::Capped => {
                    capped = true;
                    break;
                }
                Step::Stopped => return,
            }
            if published_at.elapsed() >= PUBLISH_EVERY {
                published_at = Instant::now();
                let rows = ordered_rows(&mut progress.found, &self.filter, &self.mime);
                self.hub.set_list(&self.topic, rows);
            }
        }
        let mut rows = ordered_rows(&mut progress.found, &self.filter, &self.mime);
        if capped && progress.found.len() < MOST_RESULTS {
            rows.push(json!({"id": "", "capped": true}));
        }
        self.hub.set_list(&self.topic, rows);
    }

    fn walk_folder(
        &self,
        folder: &Path,
        readers: &Readers<'_>,
        progress: &mut Progress,
        stop: &StopFlag,
    ) -> Step {
        let Ok(listing) = fs::read_dir(folder) else {
            return Step::Went;
        };
        let wanted = self.query.to_lowercase();
        for item in listing.flatten() {
            if stop.is_set() {
                return Step::Stopped;
            }
            progress.read += 1;
            if progress.read > MOST_ENTRIES_READ
                || progress.started.elapsed() > LONGEST_WALK
                || progress.found.len() == MOST_RESULTS
            {
                return Step::Capped;
            }
            let Ok(name) = item.file_name().into_string() else {
                continue;
            };
            if name.starts_with('.') && !self.hidden_shown {
                continue;
            }
            if item.file_type().is_ok_and(|kind| kind.is_dir()) {
                progress.queue.push_back(folder.join(&name));
            }
            if !name.to_lowercase().contains(&wanted) {
                continue;
            }
            if let Ok(entry) = readers.entry(folder, &name) {
                progress.found.push(Found {
                    folder: folder.to_path_buf(),
                    entry,
                });
            }
        }
        Step::Went
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::options::{Options, Profile};
    use crate::util::jobs::StopOnDrop;

    fn search(root: &Path) -> Search {
        let hub = Hub::new(&Options {
            profile: Profile::Test,
            dir: PathBuf::new(),
            socket: PathBuf::new(),
            front: PathBuf::new(),
            pidfile: PathBuf::new(),
            observe: false,
            allow: BTreeSet::new(),
            modules: None,
            die_with_parent: false,
            stall_check: Duration::from_secs(1),
        });
        hub.declare_core_topics();
        Search {
            topic: "core.modules".into(),
            root: root.to_path_buf(),
            query: "a".into(),
            hidden_shown: false,
            filter: RowFilter::All,
            mime: Arc::new(MimeDb::default()),
            hub,
            bus: SessionBus::default(),
        }
    }

    #[test]
    fn index_results_are_not_published_once_the_search_is_stopped() {
        let root = std::env::temp_dir().join(format!("mars-search-stop-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.txt"), "a").unwrap();
        let paths = [root.join("a.txt")];
        let owner = StopOnDrop::default();
        let stopped = search(&root);
        owner.flag().set();
        stopped.publish_found(&paths, &owner.flag());
        let rows = |search: &Search| search.hub.get(&search.topic).map(|rows| rows.to_string());
        assert!(!rows(&stopped).unwrap_or_default().contains("a.txt"));
        let running = search(&root);
        running.publish_found(&paths, &StopOnDrop::default().flag());
        assert!(rows(&running).unwrap_or_default().contains("a.txt"));
        fs::remove_dir_all(&root).unwrap();
    }
}
