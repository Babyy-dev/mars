use std::fs::{self, File};
use std::os::fd::OwnedFd;
use std::path::Path;

use rustix::fs::FlockOperation;
use rustix::process::{Pid, PidfdFlags};
use tokio::io::unix::AsyncFd;
use tokio::process::Child;

use crate::util;

pub(super) enum Watched {
    Child(Child),
    Adopted { pid: i32, exited: AsyncFd<OwnedFd> },
}

fn held_by_another(lock: &File) -> bool {
    rustix::fs::flock(lock, FlockOperation::NonBlockingLockShared).is_err()
}

impl Watched {
    pub(super) fn adopted(lock_path: &Path) -> Option<Watched> {
        let lock = File::open(lock_path).ok()?;
        if !held_by_another(&lock) {
            return None;
        }
        let pid: i32 = fs::read_to_string(lock_path).ok()?.trim().parse().ok()?;
        let exited = rustix::process::pidfd_open(Pid::from_raw(pid)?, PidfdFlags::NONBLOCK)
            .inspect_err(|error| log::info!("settings (pid {pid}) went away: {error}"))
            .ok()?;
        let exited = util::readable_fd(exited)
            .inspect_err(|error| log::warn!("watching settings (pid {pid}): {error}"))
            .ok()?;
        log::info!("watching settings started before this core (pid {pid})");
        Some(Watched::Adopted { pid, exited })
    }

    pub(super) fn alive(&mut self) -> bool {
        match self {
            Watched::Child(child) => matches!(child.try_wait(), Ok(None)),
            Watched::Adopted { pid, .. } => Pid::from_raw(*pid)
                .is_some_and(|pid| rustix::process::test_kill_process(pid).is_ok()),
        }
    }

    pub(super) async fn ended(&mut self) -> String {
        match self {
            Watched::Child(child) => match child.wait().await {
                Ok(status) => status.to_string(),
                Err(error) => format!("lost track: {error}"),
            },
            Watched::Adopted { pid, exited } => match exited.readable().await {
                Ok(_) => format!("pid {pid} exited"),
                Err(error) => format!("pid {pid}: lost track: {error}"),
            },
        }
    }
}
