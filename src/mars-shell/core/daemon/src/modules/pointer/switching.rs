use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::json;
use tokio::task::{Id, JoinError, JoinSet};

use super::choice::PointerChoice;
use super::fetching::Fetcher;
use super::installing::{self, Install, InstallError};
use super::look::Look;
use super::places::Places;
use super::trying::TrialWhenAsked;
use crate::mailbox::Reply;
use crate::util;

pub(super) enum Asker {
    Try {
        reply: Reply,
        choice: PointerChoice,
        over: PointerChoice,
        trial: TrialWhenAsked,
    },
    Reconcile,
}

pub(super) struct Switch {
    pub name: String,
    pub look: Look,
    pub asker: Asker,
}

pub(super) struct Prepared {
    name: String,
    installed: Result<(), InstallError>,
}

struct Preparing {
    superseded: Arc<AtomicBool>,
    task: Id,
}

pub(super) struct Switches {
    pub current: Option<Switch>,
    preparing: HashMap<String, Preparing>,
    pub tasks: JoinSet<Prepared>,
    places: Places,
    fetcher: Fetcher,
}

impl Switches {
    #[must_use]
    pub(super) fn new(places: Places, fetcher: Fetcher) -> Switches {
        Switches {
            current: None,
            preparing: HashMap::new(),
            tasks: JoinSet::new(),
            places,
            fetcher,
        }
    }

    #[must_use]
    pub(super) fn is_preparing(&self, name: &str) -> bool {
        self.preparing.contains_key(name)
    }

    pub(super) fn names_in_the_making(&self) -> impl Iterator<Item = &String> {
        self.preparing.keys()
    }

    #[must_use]
    pub(super) fn is_heading_to(&self, name: &str) -> bool {
        self.current
            .as_ref()
            .is_some_and(|switch| switch.name == name)
    }

    #[must_use]
    pub(super) fn is_trying_over(&self, in_effect: &PointerChoice) -> bool {
        self.current.as_ref().is_some_and(
            |switch| matches!(&switch.asker, Asker::Try { over, .. } if over == in_effect),
        )
    }

    pub(super) fn replace_current(&mut self) {
        let Some(replaced) = self.current.take() else {
            return;
        };
        if let Some(preparing) = self.preparing.get(&replaced.name) {
            preparing.superseded.store(true, Ordering::Relaxed);
        }
        if let Asker::Try { reply, .. } = replaced.asker {
            reply.ok(json!({}));
        }
    }

    pub(super) fn begin(&mut self, look: Look, asker: Asker) {
        self.replace_current();
        let name = look.install_name();
        self.prepare(&look);
        self.current = Some(Switch { name, look, asker });
    }

    fn prepare(&mut self, look: &Look) {
        let name = look.install_name();
        if let Some(preparing) = self.preparing.get(&name) {
            preparing.superseded.store(false, Ordering::Relaxed);
            return;
        }
        let superseded = Arc::new(AtomicBool::new(false));
        let install = Install {
            look: look.clone(),
            places: self.places.clone(),
            work: self
                .places
                .work
                .join(format!("{name}.{}", util::random_hex())),
            fetcher: self.fetcher.clone(),
            superseded: Arc::clone(&superseded),
        };
        let task_name = name.clone();
        let task = self.tasks.spawn(async move {
            let installed = installing::installed(&install).await;
            removed_if_there(&install.work).await;
            Prepared {
                name: task_name,
                installed,
            }
        });
        self.preparing.insert(
            name,
            Preparing {
                superseded,
                task: task.id(),
            },
        );
    }

    pub(super) fn done(
        &mut self,
        joined: Result<(Id, Prepared), JoinError>,
    ) -> Option<(Switch, Result<(), InstallError>)> {
        let Prepared { name, installed } = match joined {
            Ok((_, prepared)) => prepared,
            Err(error) => Prepared {
                name: self.name_of_task(error.id())?,
                installed: Err(InstallError::Stopped(error)),
            },
        };
        self.preparing.remove(&name);
        let switch = self.current.take_if(|switch| switch.name == name)?;
        if matches!(installed, Err(InstallError::Superseded)) {
            self.prepare(&switch.look);
            self.current = Some(switch);
            return None;
        }
        Some((switch, installed))
    }

    fn name_of_task(&self, task: Id) -> Option<String> {
        self.preparing
            .iter()
            .find(|(_, preparing)| preparing.task == task)
            .map(|(name, _)| name.clone())
    }
}

pub(super) async fn removed_if_there(folder: &Path) {
    match tokio::fs::remove_dir_all(folder).await {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => log::warn!("{}: {error}", folder.display()),
    }
}
