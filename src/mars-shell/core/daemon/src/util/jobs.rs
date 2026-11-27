use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use tokio::task::AbortHandle;

#[derive(Default)]
pub(crate) struct StopOnDrop {
    stop: Arc<AtomicBool>,
    tasks: Vec<AbortHandle>,
}

impl StopOnDrop {
    #[must_use]
    pub(crate) fn flag(&self) -> StopFlag {
        StopFlag(Arc::clone(&self.stop))
    }

    pub(crate) fn owns(&mut self, task: AbortHandle) {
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

#[derive(Clone, Default)]
pub(crate) struct StopFlag(Arc<AtomicBool>);

impl StopFlag {
    #[must_use]
    pub(crate) fn is_set(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    pub(crate) fn set(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[derive(Clone, Default)]
pub(crate) struct PauseGate(Arc<(Mutex<bool>, Condvar)>);

impl PauseGate {
    pub(crate) fn pause(&self) {
        *self.paused() = true;
    }

    pub(crate) fn resume(&self) {
        *self.paused() = false;
        self.0.1.notify_all();
    }

    pub(crate) fn wake(&self) {
        self.0.1.notify_all();
    }

    pub(crate) fn wait_while_paused(&self, stop: &StopFlag) {
        let paused = self.paused();
        let _released = self
            .0
            .1
            .wait_while(paused, |paused| *paused && !stop.is_set())
            .expect("no code panics under the pause lock");
    }

    fn paused(&self) -> MutexGuard<'_, bool> {
        self.0
            .0
            .lock()
            .expect("no code panics under the pause lock")
    }
}
