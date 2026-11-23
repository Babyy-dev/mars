use std::collections::HashMap;
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;
use tokio::time::Instant;

use super::Done;
use super::row::Row;

const PROBE_LIMIT: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(super) struct FreeSpace {
    known: HashMap<String, u64>,
    stuck_after: HashMap<String, Instant>,
}

fn free_bytes(path: &str) -> Option<u64> {
    let stats = rustix::fs::statvfs(path).ok()?;
    stats.f_bavail.checked_mul(stats.f_frsize)
}

impl FreeSpace {
    pub(super) fn probe(&mut self, paths: Vec<String>, done: &UnboundedSender<Done>) {
        let now = Instant::now();
        self.known.retain(|path, _| paths.contains(path));
        for path in paths {
            if self.stuck_after.contains_key(&path) {
                continue;
            }
            self.stuck_after.insert(path.clone(), now + PROBE_LIMIT);
            let done = done.clone();
            tokio::task::spawn_blocking(move || {
                let free = free_bytes(&path);
                crate::util::send_if_listening(&done, Done::Free { path, free });
            });
        }
    }

    pub(super) fn finished(&mut self, path: String, free: Option<u64>) {
        self.stuck_after.remove(&path);
        match free {
            Some(free) => self.known.insert(path, free),
            None => self.known.remove(&path),
        };
    }

    pub(super) fn fill(&self, row: &mut Row, now: Instant) {
        let Some(path) = &row.path else { return };
        row.free = self.known.get(path).copied();
        row.busy = self
            .stuck_after
            .get(path)
            .is_some_and(|stuck_after| now >= *stuck_after);
    }

    #[must_use]
    pub(super) fn next_stuck(&self, now: Instant) -> Option<Instant> {
        self.stuck_after
            .values()
            .copied()
            .filter(|stuck_after| *stuck_after > now)
            .min()
    }
}
