use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::time::{Instant, MissedTickBehavior, interval};

use super::size_walk::{Counts, Totals, walk};
use crate::hub::Hub;
use crate::util::jobs::StopFlag;

const PUBLISH_EVERY: Duration = Duration::from_millis(250);
const STALLED_AFTER: Duration = Duration::from_secs(5);

pub(super) struct Sizing {
    pub topic: String,
    pub roots: Vec<PathBuf>,
    pub stop: StopFlag,
    pub hub: Hub,
}

#[must_use]
pub(super) fn state(totals: Totals, done: bool, stalled: bool) -> Value {
    json!({
        "bytes": totals.bytes,
        "on_disk": totals.on_disk,
        "files": totals.files,
        "folders": totals.folders,
        "unreadable": totals.unreadable,
        "other_mounts": totals.other_mounts,
        "done": done,
        "stalled": stalled,
    })
}

impl Sizing {
    pub(super) async fn run(self) -> Totals {
        let counts = Arc::new(Counts::default());
        let walking = {
            let (roots, counts, stop) = (self.roots, Arc::clone(&counts), self.stop);
            tokio::task::spawn_blocking(move || {
                let roots: Vec<_> = roots.iter().map(PathBuf::as_path).collect();
                walk(&roots, &counts, &stop);
            })
        };
        tokio::pin!(walking);
        let mut ticks = interval(PUBLISH_EVERY);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let (mut seen, mut moved_at) = (0, Instant::now());
        loop {
            tokio::select! {
                finished = &mut walking => {
                    if let Err(error) = finished {
                        log::warn!("props: size walk failed: {error}");
                    }
                    break;
                }
                _ = ticks.tick() => {
                    let totals = counts.totals();
                    if totals.entries() != seen {
                        (seen, moved_at) = (totals.entries(), Instant::now());
                    }
                    let stalled = moved_at.elapsed() > STALLED_AFTER;
                    self.hub.set_state(&self.topic, state(totals, false, stalled));
                }
            }
        }
        let totals = counts.totals();
        self.hub.set_state(&self.topic, state(totals, true, false));
        totals
    }
}
