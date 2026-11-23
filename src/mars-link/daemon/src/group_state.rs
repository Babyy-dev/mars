use std::fs;
use std::io;
use std::os::fd::OwnedFd;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;

use rustix::fs::inotify;
use rustix::io::Errno;
use serde::Deserialize;
use serde::Serialize;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use zbus::zvariant::Type;

use crate::readable_fd::readable_fd;

const GROUP_RUN: &str = "/run/mars-link-group";
const STATE_FILE: &str = "state.json";
const EVENTS_BUFFER_LEN: usize = 4096;

#[derive(Clone, Default, PartialEq, Eq, Serialize, Type, Debug)]
pub(crate) struct GroupStatus {
    state: String,
    detail: String,
}

#[derive(Deserialize)]
struct StateFile {
    state: String,
    #[serde(default)]
    detail: String,
}

#[derive(Clone)]
pub(crate) struct GroupState {
    dir: Arc<Path>,
    status: watch::Sender<GroupStatus>,
    watching: Arc<Mutex<Option<JoinHandle<()>>>>,
}

impl GroupState {
    pub(crate) fn new() -> Self {
        Self::in_dir(PathBuf::from(GROUP_RUN))
    }

    fn in_dir(dir: PathBuf) -> Self {
        Self {
            dir: Arc::from(dir),
            status: watch::Sender::new(GroupStatus::default()),
            watching: Arc::new(Mutex::new(None)),
        }
    }

    pub(crate) fn status(&self) -> GroupStatus {
        self.status.borrow().clone()
    }

    pub(crate) fn changes(&self) -> watch::Receiver<GroupStatus> {
        self.status.subscribe()
    }

    pub(crate) fn set_running(&self, running: bool) {
        let mut watching = mars_link_core::lock(&self.watching);
        if running && watching.is_none() {
            let task = watch_state(Arc::clone(&self.dir), self.status.clone());
            *watching = Some(tokio::spawn(task));
        } else if !running && let Some(task) = watching.take() {
            task.abort();
            self.status.send_replace(GroupStatus::default());
        }
    }
}

async fn watch_state(dir: Arc<Path>, status: watch::Sender<GroupStatus>) {
    if let Err(error) = follow_file(&dir, &status).await {
        log::warn!("can't watch the direct Wi-Fi group's state: {error}");
    }
}

async fn follow_file(dir: &Path, status: &watch::Sender<GroupStatus>) -> io::Result<()> {
    let events = readable_fd(inotify::init(
        inotify::CreateFlags::CLOEXEC | inotify::CreateFlags::NONBLOCK,
    )?)?;
    let mut parent_watch = None;
    loop {
        watch_dir_or_parent(events.get_ref(), dir, &mut parent_watch);
        status.send_if_modified(|current| {
            let read = read_status(&dir.join(STATE_FILE));
            let changed = *current != read;
            *current = read;
            changed
        });
        let mut guard = events.readable().await?;
        drain(guard.get_inner());
        guard.clear_ready();
    }
}

fn watch_dir_or_parent(events: &OwnedFd, dir: &Path, parent_watch: &mut Option<i32>) {
    let in_dir = inotify::WatchFlags::CREATE
        | inotify::WatchFlags::MOVED_TO
        | inotify::WatchFlags::DELETE_SELF;
    if inotify::add_watch(events, dir, in_dir).is_ok() {
        if let Some(wd) = parent_watch.take() {
            inotify::remove_watch(events, wd).ok();
        }
    } else if parent_watch.is_none()
        && let Some(parent) = dir.parent()
    {
        *parent_watch = inotify::add_watch(events, parent, inotify::WatchFlags::CREATE).ok();
    }
}

fn drain(events: &OwnedFd) {
    let mut buffer = [0; EVENTS_BUFFER_LEN];
    loop {
        match rustix::io::read(events, &mut buffer[..]) {
            Ok(0) | Err(Errno::AGAIN) => return,
            Ok(_) | Err(Errno::INTR) => {}
            Err(_) => return,
        }
    }
}

fn read_status(path: &Path) -> GroupStatus {
    fs::read(path)
        .ok()
        .and_then(|bytes| parse(&bytes))
        .unwrap_or_default()
}

fn parse(bytes: &[u8]) -> Option<GroupStatus> {
    let file: StateFile = serde_json::from_slice(bytes).ok()?;
    Some(GroupStatus {
        state: file.state,
        detail: file.detail,
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn the_hotspots_state_file_gives_state_and_detail() {
        let text = br#"{"state": "error", "detail": "Can't share channel 149", "since": 1.5}"#;
        let status = parse(text).unwrap();
        assert_eq!(status.state, "error");
        assert_eq!(status.detail, "Can't share channel 149");
        assert_eq!(parse(br#"{"state": "on"}"#).unwrap().detail, "");
        assert!(parse(b"{").is_none());
    }

    #[test]
    fn the_wire_shape_is_two_strings() {
        assert_eq!(GroupStatus::SIGNATURE, <(String, String)>::SIGNATURE);
    }

    #[tokio::test]
    async fn follows_the_file_while_running_and_clears_when_stopped() {
        let parent = std::env::temp_dir().join(format!("group-state-{}", std::process::id()));
        fs::create_dir_all(&parent).unwrap();
        let dir = parent.join("run");
        let state = GroupState::in_dir(dir.clone());
        let mut changes = state.changes();
        state.set_running(true);
        fs::create_dir(&dir).unwrap();
        fs::write(
            dir.join("state.tmp"),
            r#"{"state":"error","detail":"No region"}"#,
        )
        .unwrap();
        fs::rename(dir.join("state.tmp"), dir.join(STATE_FILE)).unwrap();
        tokio::time::timeout(
            Duration::from_secs(5),
            changes.wait_for(|s| s.state == "error"),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(state.status().detail, "No region");
        fs::write(dir.join("state.tmp"), r#"{"state":"on"}"#).unwrap();
        fs::rename(dir.join("state.tmp"), dir.join(STATE_FILE)).unwrap();
        tokio::time::timeout(
            Duration::from_secs(5),
            changes.wait_for(|s| s.state == "on"),
        )
        .await
        .unwrap()
        .unwrap();
        state.set_running(false);
        assert_eq!(state.status(), GroupStatus::default());
        fs::remove_dir_all(&parent).unwrap();
    }
}
