use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

#[derive(Clone, Default)]
pub(super) struct OneChange(Arc<Mutex<()>>);

impl OneChange {
    pub(super) fn wait_turn(&self) -> MutexGuard<'_, ()> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn while_turn<T>(&self, change: impl FnOnce() -> T) -> T {
        let _turn = self.wait_turn();
        change()
    }
}
