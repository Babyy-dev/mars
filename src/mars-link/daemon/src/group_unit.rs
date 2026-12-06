use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::SystemTime;

use futures_lite::Stream;
use futures_lite::StreamExt;
use nix::sys::signal::Signal;
use zbus::Connection;

use crate::root_state::GaveUpWith;
use crate::systemd::Systemd;
use crate::systemd::would_cancel_a_queued_job;

pub(crate) const GROUP_INTERFACE: &str = "ap0";
const TRY_AGAIN: Signal = Signal::SIGUSR1;

pub(crate) enum GroupRun {
    Started {
        at: SystemTime,
    },
    Up,
    Down,
    GaveUp {
        with: GaveUpWith,
        run_started: SystemTime,
    },
}

#[derive(Clone)]
pub(crate) struct GroupUnit {
    systemd: Systemd,
    group: String,
    hotspot: String,
    kept_loaded: Arc<AtomicBool>,
}

pub(crate) fn hotspot_unit(user: &str) -> String {
    format!("mars-hotspot@{user}.service")
}

impl GroupUnit {
    pub(crate) fn new(system: Connection, user: &str) -> Self {
        Self {
            systemd: Systemd::new(system),
            group: format!("mars-link-group@{user}.service"),
            hotspot: hotspot_unit(user),
            kept_loaded: Arc::default(),
        }
    }

    pub(crate) async fn set(
        &self,
        wanted: bool,
        unjudged_start: Option<SystemTime>,
    ) -> zbus::Result<GroupRun> {
        let running = self.is_up().await;
        if wanted && !running && !self.systemd.is_up(&self.hotspot).await {
            match self.gave_up_since(unjudged_start).await {
                Some(gave_up) => Ok(gave_up),
                None => self.start().await,
            }
        } else if !wanted && running {
            log::info!("stopping the direct Wi-Fi group");
            self.systemd
                .stop(&self.group)
                .await
                .map(|()| GroupRun::Down)
        } else if running {
            Ok(GroupRun::Up)
        } else {
            Ok(GroupRun::Down)
        }
    }

    pub(crate) async fn is_up(&self) -> bool {
        self.systemd.is_up(&self.group).await
    }

    async fn gave_up_since(&self, start: Option<SystemTime>) -> Option<GroupRun> {
        let start = start?;
        let exit = self
            .systemd
            .last_exit(&self.group)
            .await
            .inspect_err(|error| {
                log::debug!("can't tell how the direct Wi-Fi group's last run ended: {error}");
            })
            .ok()??;
        if exit.started < start {
            return None;
        }
        Some(GroupRun::GaveUp {
            with: GaveUpWith::from_exit_status(exit.status)?,
            run_started: exit.started,
        })
    }

    async fn start(&self) -> zbus::Result<GroupRun> {
        log::info!("starting the direct Wi-Fi group");
        self.keep_loaded().await;
        let at = SystemTime::now();
        match self
            .systemd
            .start_without_cancelling_jobs(&self.group)
            .await
        {
            Ok(()) => Ok(GroupRun::Started { at }),
            Err(error) if would_cancel_a_queued_job(&error) => {
                log::info!("the direct Wi-Fi group waits: ap0 has a start or stop queued");
                Ok(GroupRun::Down)
            }
            Err(error) => Err(error),
        }
    }

    async fn keep_loaded(&self) {
        if self.kept_loaded.load(Ordering::Relaxed) {
            return;
        }
        match self.systemd.keep_loaded(&self.group).await {
            Ok(()) => self.kept_loaded.store(true, Ordering::Relaxed),
            Err(error) => log::warn!(
                "a run of the direct Wi-Fi group that gives up may be started again: {error}"
            ),
        }
    }

    pub(crate) async fn ap0_released(
        &self,
    ) -> zbus::Result<impl Stream<Item = ()> + Unpin + Send + use<>> {
        self.systemd.subscribe().await?;
        let hotspot = self.systemd.stops(&self.hotspot).await?;
        let group = self.systemd.stops(&self.group).await?;
        Ok(hotspot.or(group))
    }

    pub(crate) async fn try_again(&self) -> zbus::Result<()> {
        if !self.systemd.is_up(&self.group).await {
            return Ok(());
        }
        log::info!("asking the direct Wi-Fi group to try its channel again");
        self.systemd
            .signal_main_process(&self.group, TRY_AGAIN as i32)
            .await
    }
}
