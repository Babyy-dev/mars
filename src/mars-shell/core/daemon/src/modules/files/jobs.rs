use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::task::AbortHandle;

#[derive(Default)]
pub(super) struct StopOnDrop {
    stop: Arc<AtomicBool>,
    tasks: Vec<AbortHandle>,
}

impl StopOnDrop {
    #[must_use]
    pub(super) fn flag(&self) -> StopFlag {
        StopFlag(Arc::clone(&self.stop))
    }

    pub(super) fn owns(&mut self, task: AbortHandle) {
        self.tasks.push(task);
    }
}

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for task in &self.tasks {
            task.abort();
        }
    }
}

#[derive(Clone)]
pub(super) struct StopFlag(Arc<AtomicBool>);

impl StopFlag {
    #[must_use]
    pub(super) fn is_set(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    pub(super) fn set(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
}
