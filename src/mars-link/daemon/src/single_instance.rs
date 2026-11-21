use std::fs::File;
use std::fs::OpenOptions;
use std::io;
use std::path::Path;

use rustix::fs::FlockOperation;

const LOCK_FILE: &str = "daemon.lock";

#[derive(Debug, thiserror::Error)]
pub(crate) enum Refused {
    #[error("another mars-link is already running with {0}")]
    AlreadyRunning(String),
    #[error("couldn't open the lock in {0}: {1}")]
    Open(String, io::Error),
}

#[derive(Debug)]
pub(crate) struct OnlyInstance {
    _lock: File,
}

pub(crate) fn claim(state_dir: &Path) -> Result<OnlyInstance, Refused> {
    let shown = state_dir.display().to_string();
    std::fs::create_dir_all(state_dir).map_err(|error| Refused::Open(shown.clone(), error))?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(state_dir.join(LOCK_FILE))
        .map_err(|error| Refused::Open(shown.clone(), error))?;
    match rustix::fs::flock(&lock, FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => Ok(OnlyInstance { _lock: lock }),
        Err(rustix::io::Errno::WOULDBLOCK) => Err(Refused::AlreadyRunning(shown)),
        Err(error) => Err(Refused::Open(shown, error.into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_daemon_on_the_same_state_is_refused_until_the_first_ends() {
        let dir = std::env::temp_dir().join(format!("mars-link-single-{}", std::process::id()));
        let first = claim(&dir).expect("the first claim succeeds");
        assert!(matches!(claim(&dir), Err(Refused::AlreadyRunning(_))));
        drop(first);
        assert!(claim(&dir).is_ok());
        std::fs::remove_dir_all(&dir).ok();
    }
}
