use std::io;
use std::os::unix::process::CommandExt;
use std::process::Command;

use tokio::sync::oneshot;

pub(crate) struct Spawned {
    pub pid: Option<u32>,
    pub exited: oneshot::Receiver<()>,
}

pub(crate) fn spawn_in_own_session(mut command: Command) -> io::Result<tokio::process::Child> {
    // SAFETY: setsid is async-signal-safe; nothing else runs between fork and exec.
    unsafe {
        command.pre_exec(|| rustix::process::setsid().map(drop).map_err(Into::into));
    }
    tokio::process::Command::from(command).spawn()
}

pub(crate) fn spawn_detached(command: Command) -> io::Result<()> {
    spawn_detached_watched(command).map(drop)
}

pub(crate) fn spawn_detached_watched(command: Command) -> io::Result<Spawned> {
    spawn_in_own_session(command).map(reaped_when_done)
}

pub(crate) fn reaped_when_done(mut child: tokio::process::Child) -> Spawned {
    let pid = child.id();
    let (exit_sent, exited) = oneshot::channel();
    tokio::spawn(async move {
        if let Err(error) = child.wait().await {
            log::warn!("reaping a started program: {error}");
        }
        exit_sent.send(()).ok();
    });
    Spawned { pid, exited }
}
