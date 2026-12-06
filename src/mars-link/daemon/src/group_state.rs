use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::SystemTime;

use rustix::fs::inotify;
use serde::Serialize;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use zbus::zvariant::Type;

use crate::path_watch::PathWatch;
use crate::root_state;
use crate::root_state::RootRun;

const GROUP_RUN: &str = "/run/mars-link-group";
const STATE_FILE: &str = "state.json";
const DEAD_GROUP: &str = "error";

#[derive(Clone, Default, PartialEq, Eq, Serialize, Type, Debug)]
pub(crate) struct GroupStatus {
    state: String,
    detail: String,
}

impl GroupStatus {
    fn gave_up(reason: &str) -> Self {
        Self {
            state: DEAD_GROUP.to_owned(),
            detail: reason.to_owned(),
        }
    }
}

#[derive(Clone)]
pub(crate) struct GroupState {
    dir: Arc<Path>,
    user: Arc<str>,
    status: watch::Sender<GroupStatus>,
    following: Arc<Mutex<Option<Following>>>,
    watch_failing: Arc<AtomicBool>,
}

struct Following {
    started_at: SystemTime,
    task: JoinHandle<()>,
}

impl Following {
    fn ended(&self) -> bool {
        self.task.is_finished()
    }
}

impl Drop for Following {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Follower {
    dir: Arc<Path>,
    user: Arc<str>,
    started_at: SystemTime,
    status: watch::Sender<GroupStatus>,
    watch_failing: Arc<AtomicBool>,
}

impl GroupState {
    pub(crate) fn new(user: &str) -> Self {
        Self::in_dir(PathBuf::from(GROUP_RUN), user)
    }

    fn in_dir(dir: PathBuf, user: &str) -> Self {
        Self {
            dir: Arc::from(dir),
            user: Arc::from(user),
            status: watch::Sender::new(GroupStatus::default()),
            following: Arc::new(Mutex::new(None)),
            watch_failing: Arc::new(AtomicBool::new(false)),
        }
    }

    pub(crate) fn user(&self) -> &str {
        &self.user
    }

    pub(crate) fn status(&self) -> GroupStatus {
        self.status.borrow().clone()
    }

    pub(crate) fn changes(&self) -> watch::Receiver<GroupStatus> {
        self.status.subscribe()
    }

    pub(crate) fn follow_run_started_at(&self, started_at: SystemTime) {
        *mars_link_core::lock(&self.following) = Some(self.following_from(started_at));
    }

    pub(crate) fn follow_run_already_up(&self) {
        let mut following = mars_link_core::lock(&self.following);
        match following.as_ref() {
            Some(going) if !going.ended() => {}
            Some(ended) => {
                let started_at = ended.started_at;
                *following = Some(self.following_from(started_at));
            }
            None => *following = Some(self.following_from(SystemTime::now())),
        }
    }

    fn following_from(&self, started_at: SystemTime) -> Following {
        let follower = Follower {
            dir: Arc::clone(&self.dir),
            user: Arc::clone(&self.user),
            started_at,
            status: self.status.clone(),
            watch_failing: Arc::clone(&self.watch_failing),
        };
        Following {
            started_at,
            task: tokio::spawn(follower.watch_state()),
        }
    }

    pub(crate) fn stop_following(&self) {
        mars_link_core::lock(&self.following).take();
        self.show(GroupStatus::default());
    }

    pub(crate) fn show_gave_up(&self, reason: &str) {
        mars_link_core::lock(&self.following).take();
        self.show(GroupStatus::gave_up(reason));
    }

    fn show(&self, shown: GroupStatus) {
        self.status.send_if_modified(|current| {
            let changed = *current != shown;
            *current = shown;
            changed
        });
    }

    #[must_use]
    pub(crate) fn reason_since(&self, started_at: SystemTime) -> Option<String> {
        root_state::reason_since(&self.dir.join(STATE_FILE), &self.user, started_at)
    }
}

impl Follower {
    async fn watch_state(self) {
        let error = match PathWatch::on(
            &self.dir,
            inotify::WatchFlags::CREATE | inotify::WatchFlags::MOVED_TO,
        ) {
            Ok(folder) => {
                if self.watch_failing.swap(false, Ordering::Relaxed) {
                    log::info!("the direct Wi-Fi group's state is followed again");
                }
                self.follow_file(&folder).await
            }
            Err(error) => error,
        };
        if !self.watch_failing.swap(true, Ordering::Relaxed) {
            log::warn!(
                "can't watch the direct Wi-Fi group's state in {}: {error}",
                self.dir.display()
            );
        }
    }

    async fn follow_file(&self, folder: &PathWatch) -> io::Error {
        let file = self.dir.join(STATE_FILE);
        loop {
            self.status.send_if_modified(|current| {
                let read = status_of(root_state::read_since(&file, &self.user, self.started_at));
                let changed = *current != read;
                *current = read;
                changed
            });
            if let Err(error) = folder.changed().await {
                return error;
            }
        }
    }
}

fn status_of(run: Option<RootRun>) -> GroupStatus {
    match run {
        Some(RootRun::Going(run)) => GroupStatus {
            state: run.state,
            detail: run.detail,
        },
        Some(RootRun::GaveUp { reason }) => GroupStatus::gave_up(&reason),
        None => GroupStatus::default(),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_group_that_gave_up_shows_as_not_running_with_its_reason() {
        let status = status_of(Some(RootRun::GaveUp {
            reason: "No Wi-Fi adapter".to_owned(),
        }));
        assert_eq!(
            (status.state.as_str(), status.detail.as_str()),
            ("error", "No Wi-Fi adapter")
        );
        assert_eq!(status_of(None), GroupStatus::default());
    }

    #[test]
    fn the_wire_shape_is_two_strings() {
        assert_eq!(GroupStatus::SIGNATURE, <(String, String)>::SIGNATURE);
    }

    fn write_state(dir: &Path, state: &str) {
        fs::write(dir.join("state.tmp"), state).unwrap();
        fs::rename(dir.join("state.tmp"), dir.join(STATE_FILE)).unwrap();
    }

    fn made_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("group-state-{name}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    async fn wait_for(changes: &mut watch::Receiver<GroupStatus>, state: &str) {
        tokio::time::timeout(
            Duration::from_secs(5),
            changes.wait_for(|status| status.state == state),
        )
        .await
        .unwrap()
        .unwrap();
    }

    #[tokio::test]
    async fn follows_the_file_while_running_and_clears_when_stopped() {
        let dir = made_dir("follows");
        let state = GroupState::in_dir(dir.clone(), "alice");
        let mut changes = state.changes();
        state.follow_run_started_at(SystemTime::now());
        write_state(
            &dir,
            r#"{"state":"error","detail":"No region","user":"alice"}"#,
        );
        wait_for(&mut changes, "error").await;
        assert_eq!(state.status().detail, "No region");
        write_state(&dir, r#"{"state":"on","user":"alice"}"#);
        wait_for(&mut changes, "on").await;
        state.stop_following();
        assert_eq!(state.status(), GroupStatus::default());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn another_users_run_is_not_shown() {
        let dir = made_dir("another");
        let state = GroupState::in_dir(dir.clone(), "alice");
        let mut changes = state.changes();
        state.follow_run_started_at(SystemTime::now());
        write_state(&dir, r#"{"state":"on","user":"alice"}"#);
        wait_for(&mut changes, "on").await;
        write_state(&dir, r#"{"state":"on","user":"bob"}"#);
        wait_for(&mut changes, "").await;
        state.stop_following();
        fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn a_run_that_gave_up_right_after_its_start_has_its_reason_until_the_next_start() {
        let dir = made_dir("gave-up");
        let state = GroupState::in_dir(dir.clone(), "alice");
        let mut changes = state.changes();
        let started_at = SystemTime::now();
        let since =
            started_at.duration_since(SystemTime::UNIX_EPOCH).unwrap() + Duration::from_millis(5);
        write_state(
            &dir,
            &format!(
                r#"{{"state":"failed","detail":"No Wi-Fi adapter","user":"alice","since":{}}}"#,
                since.as_secs_f64()
            ),
        );
        state.follow_run_started_at(started_at);
        wait_for(&mut changes, "error").await;
        assert_eq!(state.status().detail, "No Wi-Fi adapter");
        assert_eq!(
            state.reason_since(started_at).as_deref(),
            Some("No Wi-Fi adapter")
        );
        assert_eq!(
            state.reason_since(started_at + Duration::from_secs(1)),
            None,
            "an earlier start's"
        );
        state.stop_following();
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_held_group_shows_why_until_it_is_unwanted() {
        let state = GroupState::in_dir(made_dir("held"), "alice");
        state.show_gave_up("In use by another user");
        assert_eq!(
            state.status(),
            GroupStatus::gave_up("In use by another user")
        );
        state.stop_following();
        assert_eq!(state.status(), GroupStatus::default());
        fs::remove_dir_all(&*state.dir).unwrap();
    }

    #[tokio::test]
    async fn a_watch_that_ended_is_taken_again_on_the_next_check() {
        let dir = made_dir("rearmed");
        fs::remove_dir_all(&dir).unwrap();
        let state = GroupState::in_dir(dir.clone(), "alice");
        let mut changes = state.changes();
        state.follow_run_already_up();
        tokio::time::timeout(Duration::from_secs(5), async {
            while !mars_link_core::lock(&state.following)
                .as_ref()
                .is_some_and(Following::ended)
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert!(state.watch_failing.load(Ordering::Relaxed));
        fs::create_dir_all(&dir).unwrap();
        state.follow_run_already_up();
        write_state(&dir, r#"{"state":"on"}"#);
        wait_for(&mut changes, "on").await;
        assert!(!state.watch_failing.load(Ordering::Relaxed));
        state.stop_following();
        fs::remove_dir_all(&dir).unwrap();
    }
}
