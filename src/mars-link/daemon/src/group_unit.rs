use futures_lite::Stream;
use futures_lite::StreamExt;
use nix::sys::signal::Signal;
use zbus::Connection;

use crate::systemd::Systemd;
use crate::systemd::would_cancel_a_queued_job;

pub(crate) const GROUP_INTERFACE: &str = "ap0";
const TRY_AGAIN: Signal = Signal::SIGUSR1;

#[derive(Clone)]
pub(crate) struct GroupUnit {
    systemd: Systemd,
    group: String,
    hotspot: String,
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
        }
    }

    pub(crate) async fn set(&self, wanted: bool) -> zbus::Result<bool> {
        let running = self.systemd.is_up(&self.group).await;
        if wanted && !running && !self.systemd.is_up(&self.hotspot).await {
            log::info!("starting the direct Wi-Fi group");
            match self
                .systemd
                .start_without_cancelling_jobs(&self.group)
                .await
            {
                Ok(()) => Ok(true),
                Err(error) if would_cancel_a_queued_job(&error) => {
                    log::info!("the direct Wi-Fi group waits: ap0 has a start or stop queued");
                    Ok(false)
                }
                Err(error) => Err(error),
            }
        } else if !wanted && running {
            log::info!("stopping the direct Wi-Fi group");
            self.systemd.stop(&self.group).await.map(|()| false)
        } else {
            Ok(running)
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
