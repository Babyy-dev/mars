use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::time::Instant;

use super::search_path::SearchPath;
use crate::util::desktop;
use crate::util::inotify::{self, Event, Happened, Inotify};

const LIST_ENDINGS: [&str; 2] = ["mimeapps.list", "xdg-terminals.list"];
const ENTRY_ENDING: &str = ".desktop";
const APPLICATIONS: &str = "applications";
pub(super) const QUIET: Duration = Duration::from_millis(150);
pub(super) const LONGEST_WAIT: Duration = Duration::from_secs(1);

pub(super) struct DefaultsWatch {
    inotify: Inotify,
    config_watch: Option<i32>,
    app_watches: Vec<i32>,
}

impl DefaultsWatch {
    pub(super) fn start() -> io::Result<DefaultsWatch> {
        let mut watch = DefaultsWatch {
            inotify: Inotify::new()?,
            config_watch: None,
            app_watches: Vec::new(),
        };
        watch.rewatch();
        Ok(watch)
    }

    fn rewatch(&mut self) {
        for stale in self
            .config_watch
            .take()
            .into_iter()
            .chain(self.app_watches.drain(..))
        {
            self.inotify.remove(stale);
        }
        let search = SearchPath::from_env();
        self.config_watch = self.watched(&search.config_home);
        let mut folders = Vec::new();
        for dir in &search.data_dirs {
            folders_under(&dir.join(APPLICATIONS), &mut folders);
        }
        self.app_watches = folders
            .iter()
            .filter_map(|folder| self.watched(folder))
            .collect();
    }

    fn watched(&self, folder: &Path) -> Option<i32> {
        match self.inotify.add(folder, inotify::dir_changes()) {
            Ok(wd) => Some(wd),
            Err(error) => {
                log::debug!("handlers: watching {}: {error}", folder.display());
                None
            }
        }
    }

    pub(super) async fn changed(&mut self) -> io::Result<()> {
        loop {
            let events = self.inotify.events().await?;
            let changes = Changes::of(&events, self.config_watch, &self.app_watches);
            if changes.apps {
                desktop::forget_installed_apps();
            }
            if changes.folders {
                self.rewatch();
            }
            if changes.apps || changes.lists {
                return Ok(());
            }
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Changes {
    pub apps: bool,
    pub folders: bool,
    pub lists: bool,
}

impl Changes {
    #[must_use]
    pub(super) fn of(events: &[Event], config_watch: Option<i32>, app_watches: &[i32]) -> Changes {
        if events
            .iter()
            .any(|event| event.flags.contains(Happened::QUEUE_OVERFLOW))
        {
            return Changes {
                apps: true,
                folders: true,
                lists: true,
            };
        }
        let in_apps: Vec<&Event> = events
            .iter()
            .filter(|event| app_watches.contains(&event.wd))
            .collect();
        let folders = in_apps
            .iter()
            .any(|event| event.flags.contains(Happened::ISDIR));
        let apps = folders
            || in_apps
                .iter()
                .any(|event| ends_with_any(event, &[ENTRY_ENDING]));
        let lists = events.iter().any(|event| {
            (Some(event.wd) == config_watch || app_watches.contains(&event.wd))
                && !event.flags.contains(Happened::ISDIR)
                && ends_with_any(event, &LIST_ENDINGS)
        });
        Changes {
            apps,
            folders,
            lists,
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Settling {
    first: Option<Instant>,
    last: Option<Instant>,
    at_once: bool,
}

impl Settling {
    pub(super) fn at_once(&mut self, now: Instant) {
        self.first.get_or_insert(now);
        self.at_once = true;
    }

    pub(super) fn changed(&mut self, now: Instant) {
        self.first.get_or_insert(now);
        self.last = Some(now);
    }

    #[must_use]
    pub(super) fn due(&self) -> Option<Instant> {
        let first = self.first?;
        if self.at_once {
            return Some(first);
        }
        let last = self.last.unwrap_or(first);
        Some((last + QUIET).min(first + LONGEST_WAIT))
    }
}

fn ends_with_any(event: &Event, endings: &[&str]) -> bool {
    event.name_text().is_some_and(|name| {
        !name.starts_with('.') && endings.iter().any(|ending| name.ends_with(ending))
    })
}

fn folders_under(folder: &Path, out: &mut Vec<PathBuf>) {
    let Ok(children) = fs::read_dir(folder) else {
        return;
    };
    out.push(folder.to_path_buf());
    for child in children.flatten() {
        if child.file_type().is_ok_and(|kind| kind.is_dir()) {
            folders_under(&child.path(), out);
        }
    }
}
