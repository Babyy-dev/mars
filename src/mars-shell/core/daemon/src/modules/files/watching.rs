use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use crate::util::inotify::{self, Event, Happened, Inotify, Watch};

const OVERFLOW: i32 = -1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Armed {
    wd: Option<i32>,
    waiting_on: Option<i32>,
}

impl Armed {
    fn uses(self, wd: i32) -> bool {
        self.wd == Some(wd) || self.waiting_on == Some(wd)
    }
}

struct Watched {
    armed: Armed,
    users: usize,
}

pub(super) struct Change {
    pub path: PathBuf,
    pub name: Option<String>,
}

#[derive(Default)]
pub(super) struct Watches {
    inotify: Option<Inotify>,
    watched: HashMap<PathBuf, Watched>,
}

fn folder_mask() -> Watch {
    inotify::dir_changes() | Watch::ATTRIB | Watch::DELETE_SELF | Watch::MOVE_SELF
}

fn parent_mask() -> Watch {
    Watch::CREATE
        | Watch::MOVED_TO
        | Watch::DELETE_SELF
        | Watch::MOVE_SELF
        | Watch::ONLYDIR
        | Watch::MASK_ADD
}

fn on_the_way(path: &Path, name: &str) -> bool {
    path.components().any(|part| part.as_os_str() == name)
}

fn gone(flags: Happened) -> bool {
    flags.intersects(Happened::DELETE_SELF | Happened::MOVE_SELF | Happened::IGNORED)
}

impl Watches {
    pub(super) fn hold(&mut self, path: &Path) {
        if let Some(watched) = self.watched.get_mut(path) {
            watched.users += 1;
            return;
        }
        let armed = self.armed(path);
        self.watched
            .insert(path.to_path_buf(), Watched { armed, users: 1 });
    }

    fn armed(&mut self, path: &Path) -> Armed {
        let inotify = match self.inotify.take() {
            Some(inotify) => inotify,
            None => match Inotify::new() {
                Ok(inotify) => inotify,
                Err(error) => {
                    log::debug!("files: not watching {}: {error}", path.display());
                    return Armed::default();
                }
            },
        };
        let armed = match inotify.add(path, folder_mask()) {
            Ok(wd) => Armed {
                wd: Some(wd),
                waiting_on: None,
            },
            Err(error) => {
                log::debug!("files: waiting for {}: {error}", path.display());
                let waiting_on = path
                    .ancestors()
                    .skip(1)
                    .find_map(|parent| inotify.add(parent, parent_mask()).ok());
                match inotify.add(path, folder_mask()) {
                    Ok(wd) => {
                        if let Some(waiting_on) = waiting_on.filter(|wd| !self.in_use(*wd)) {
                            inotify.remove(waiting_on);
                        }
                        Armed {
                            wd: Some(wd),
                            waiting_on: None,
                        }
                    }
                    Err(_) => Armed {
                        wd: None,
                        waiting_on,
                    },
                }
            }
        };
        self.inotify = Some(inotify);
        armed
    }

    fn in_use(&self, wd: i32) -> bool {
        self.watched.values().any(|other| other.armed.uses(wd))
    }

    fn disarm(&self, armed: Armed) {
        let Some(inotify) = &self.inotify else {
            return;
        };
        for wd in [armed.wd, armed.waiting_on].into_iter().flatten() {
            if !self.in_use(wd) {
                inotify.remove(wd);
            }
        }
    }

    pub(super) fn release(&mut self, path: &Path) {
        let Some(watched) = self.watched.get_mut(path) else {
            return;
        };
        watched.users -= 1;
        if watched.users > 0 {
            return;
        }
        let armed = watched.armed;
        self.watched.remove(path);
        self.disarm(armed);
        if self.watched.is_empty() {
            self.inotify = None;
        }
    }

    pub(super) async fn events(&self) -> io::Result<Vec<Event>> {
        let Some(inotify) = &self.inotify else {
            return std::future::pending().await;
        };
        inotify.events().await
    }

    pub(super) fn changes(&mut self, events: Vec<Event>) -> Vec<Change> {
        let mut changes = Vec::new();
        for event in events {
            let all = event.wd == OVERFLOW;
            let mut rearm = Vec::new();
            for (path, watched) in &self.watched {
                if all || watched.armed.wd == Some(event.wd) {
                    changes.push(Change {
                        path: path.clone(),
                        name: if all { None } else { event.name.clone() },
                    });
                }
                let lost = watched.armed.wd == Some(event.wd) && gone(event.flags);
                let waited = watched.armed.waiting_on == Some(event.wd)
                    && (gone(event.flags)
                        || event
                            .name
                            .as_deref()
                            .is_none_or(|name| on_the_way(path, name)));
                if lost || waited || (all && watched.armed.wd.is_none()) {
                    rearm.push(path.clone());
                }
            }
            for path in rearm {
                if self.rearmed(&path, event.flags) {
                    changes.push(Change { path, name: None });
                }
            }
        }
        changes
    }

    fn rearmed(&mut self, path: &Path, flags: Happened) -> bool {
        let Some(old) = self.watched.get(path).map(|watched| watched.armed) else {
            return false;
        };
        if let Some(watched) = self.watched.get_mut(path) {
            watched.armed = Armed::default();
        }
        if flags.contains(Happened::MOVE_SELF) {
            self.disarm(old);
        } else if let Some(waiting_on) = old.waiting_on {
            self.disarm(Armed {
                wd: None,
                waiting_on: Some(waiting_on),
            });
        }
        let armed = self.armed(path);
        if let Some(watched) = self.watched.get_mut(path) {
            watched.armed = armed;
        }
        armed.wd.is_some() && old.wd.is_none()
    }
}
