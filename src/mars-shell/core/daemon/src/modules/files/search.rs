use std::collections::VecDeque;
use std::fs;
use std::os::unix::ffi::OsStrExt;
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
use super::trash::{Mount, MountTable};
use crate::hub::Hub;
use crate::modules::fileops::mounts::MountKind;
use crate::util::jobs::StopFlag;

pub(super) const MOST_RESULTS: usize = 200;
const MOST_ENTRIES_READ: usize = 200_000;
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
    mount: RootMount,
}

pub(super) struct RootMount {
    table: MountTable,
    root: PathBuf,
    real_root: PathBuf,
    top: Option<PathBuf>,
}

impl RootMount {
    pub(super) fn of(root: &Path, table: MountTable) -> RootMount {
        let real_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        let top = table.mount_of(&real_root).map(|mount| mount.top.clone());
        RootMount {
            table,
            root: root.to_path_buf(),
            real_root,
            top,
        }
    }

    pub(super) fn holds(&self, folder: &Path) -> bool {
        let Ok(below) = folder.strip_prefix(&self.root) else {
            return false;
        };
        let real = self.real_root.join(below);
        match self.table.mount_of(&real) {
            Some(mount) => self.top.as_ref() == Some(&mount.top) || walkable(mount),
            None => self.top.is_none(),
        }
    }
}

fn walkable(mount: &Mount) -> bool {
    MountKind::from_file_system(&mount.file_system) == MountKind::Local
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
                let name = path.file_name()?;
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
            mount: RootMount::of(&self.root, MountTable::read()),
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
            let name = item.file_name();
            if name.as_bytes().starts_with(b".") && !self.hidden_shown {
                continue;
            }
            let path = folder.join(&name);
            if item.file_type().is_ok_and(|kind| kind.is_dir()) && progress.mount.holds(&path) {
                progress.queue.push_back(path);
            }
            if !name.to_string_lossy().to_lowercase().contains(&wanted) {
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
    use crate::modules::files::trash::Mount;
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

    fn mount(top: &str, file_system: &str) -> Mount {
        Mount {
            top: PathBuf::from(top),
            file_system: file_system.into(),
            super_options: String::new(),
            read_only: false,
        }
    }

    #[test]
    fn the_walk_crosses_into_local_disks_but_not_onto_removable_or_stalling_mounts() {
        let table = MountTable::new(
            vec![
                mount("/", "ext4"),
                mount("/nowhere/home", "btrfs"),
                mount("/nowhere/home/nas", "fuse.sshfs"),
                mount("/nowhere/home/share", "cifs"),
                mount("/nowhere/home/usb", "vfat"),
                mount("/nowhere/home/ntfs", "fuseblk"),
                mount("/nowhere/home/disc", "iso9660"),
                mount("/nowhere/auto", "autofs"),
                mount("/proc", "proc"),
            ],
            Path::new("/nowhere/home/.local/share/Trash"),
        );
        let root = RootMount::of(Path::new("/"), table);
        assert!(root.holds(Path::new("/nowhere/home")));
        assert!(root.holds(Path::new("/nowhere/home/Documents")));
        assert!(!root.holds(Path::new("/nowhere/home/usb/photos")));
        assert!(!root.holds(Path::new("/nowhere/home/ntfs")));
        assert!(!root.holds(Path::new("/nowhere/home/disc")));
        assert!(!root.holds(Path::new("/nowhere/home/nas")));
        assert!(!root.holds(Path::new("/nowhere/home/nas/photos")));
        assert!(!root.holds(Path::new("/nowhere/home/share")));
        assert!(!root.holds(Path::new("/nowhere/auto")));
        assert!(!root.holds(Path::new("/proc")));
        let table = MountTable::new(
            vec![mount("/", "ext4"), mount("/nowhere/home/nas", "fuse.sshfs")],
            Path::new("/t"),
        );
        let nas = RootMount::of(Path::new("/nowhere/home/nas"), table);
        assert!(nas.holds(Path::new("/nowhere/home/nas/photos")));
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
