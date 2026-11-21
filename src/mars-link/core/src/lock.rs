use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::PoisonError;

pub fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
