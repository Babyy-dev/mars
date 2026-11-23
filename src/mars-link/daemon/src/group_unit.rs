use zbus::Connection;

use crate::systemd::Systemd;

pub(crate) const GROUP_INTERFACE: &str = "ap0";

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
            self.systemd.start(&self.group).await.map(|()| true)
        } else if !wanted && running {
            log::info!("stopping the direct Wi-Fi group");
            self.systemd.stop(&self.group).await.map(|()| false)
        } else {
            Ok(running)
        }
    }
}
