use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::task::{Id, JoinError, JoinSet};

use super::choice::PointerSize;
use super::fetching::Fetcher;
use super::installing::{self, Install, InstallError};
use super::look::Look;
use super::places::Places;
use super::switching::removed_if_there;
use crate::util;

struct Redraw {
    size: PointerSize,
    superseded: Arc<AtomicBool>,
    task: Id,
}

pub(super) struct Redrawn {
    name: String,
    size: PointerSize,
    outcome: Result<(), InstallError>,
}

pub(super) struct Redraws {
    running: HashMap<String, Redraw>,
    pub tasks: JoinSet<Redrawn>,
    places: Places,
    fetcher: Fetcher,
}

impl Redraws {
    #[must_use]
    pub(super) fn new(places: Places, fetcher: Fetcher) -> Redraws {
        Redraws {
            running: HashMap::new(),
            tasks: JoinSet::new(),
            places,
            fetcher,
        }
    }

    pub(super) fn names(&self) -> impl Iterator<Item = &String> {
        self.running.keys()
    }

    pub(super) async fn follow(&mut self, look: &Look) {
        let name = look.install_name();
        if let Some(running) = self.running.get(&name) {
            if running.size == look.size {
                return;
            }
            running.superseded.store(true, Ordering::Relaxed);
        } else if installing::drawn_size(&self.places.icons.join(&name)).await
            == Some(look.size.px())
        {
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
        let size = look.size;
        let task = self.tasks.spawn(async move {
            let outcome = installing::installed(&install).await;
            removed_if_there(&install.work).await;
            Redrawn {
                name: task_name,
                size,
                outcome,
            }
        });
        self.running.insert(
            name,
            Redraw {
                size,
                superseded,
                task: task.id(),
            },
        );
    }

    pub(super) fn done(&mut self, joined: Result<(Id, Redrawn), JoinError>) {
        match joined {
            Ok((
                task,
                Redrawn {
                    name,
                    size,
                    outcome,
                },
            )) => {
                self.running.retain(|_, running| running.task != task);
                match outcome {
                    Ok(()) | Err(InstallError::Superseded) => {}
                    Err(error) => log::warn!(
                        "redrawing the Xcursor pictures of {name} at {} px: {error}",
                        size.px()
                    ),
                }
            }
            Err(error) => {
                self.running.retain(|_, running| running.task != error.id());
                log::warn!("redrawing a pointer's Xcursor pictures: {error}");
            }
        }
    }
}
