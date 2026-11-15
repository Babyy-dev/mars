use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::Path;

use crate::util::inotify;
use crate::util::inotify::Event;
use crate::util::inotify::Inotify;

use super::paths;

pub(super) struct Changed {
    pub state: bool,
    pub kitchen_list: bool,
}

struct Watched {
    dir: i32,
    file_name: String,
}

impl Watched {
    fn new(inotify: &Inotify, file: &Path) -> Option<Watched> {
        let dir = file.parent()?;
        fs::create_dir_all(dir).ok()?;
        let dir = inotify.add(dir, inotify::dir_changes()).ok()?;
        let file_name = file.file_name().map(OsStr::to_string_lossy)?.into_owned();
        Some(Watched { dir, file_name })
    }

    fn changed(&self, events: &[Event]) -> bool {
        events.iter().any(|event| {
            event.wd == self.dir && event.name.as_deref() == Some(self.file_name.as_str())
        })
    }
}

fn changed_in(watched: Option<&Watched>, events: &[Event]) -> bool {
    watched.is_some_and(|watched| watched.changed(events))
}

pub(super) struct Watches {
    inotify: Inotify,
    state: Option<Watched>,
    kitchen_list: Option<Watched>,
}

impl Watches {
    pub(super) fn new() -> io::Result<Watches> {
        let inotify = Inotify::new()?;
        let state = Watched::new(&inotify, &paths::state_file());
        let kitchen_list = Watched::new(&inotify, &paths::kitchen_file());
        Ok(Watches {
            inotify,
            state,
            kitchen_list,
        })
    }

    pub(super) fn any(&self) -> bool {
        self.state.is_some() || self.kitchen_list.is_some()
    }

    pub(super) async fn events(&self) -> io::Result<Vec<Event>> {
        self.inotify.events().await
    }

    pub(super) fn changed(&self, events: &[Event]) -> Changed {
        Changed {
            state: changed_in(self.state.as_ref(), events),
            kitchen_list: changed_in(self.kitchen_list.as_ref(), events),
        }
    }
}
