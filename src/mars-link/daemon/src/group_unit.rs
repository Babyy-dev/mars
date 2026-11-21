use zbus::Connection;

use crate::systemd::Systemd;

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

    pub(crate) async fn set(&self, wanted: bool) -> zbus::Result<()> {
        let running = self.systemd.is_up(&self.group).await;
        if wanted && !running && !self.systemd.is_up(&self.hotspot).await {
            log::info!("starting the direct Wi-Fi group");
            self.systemd.start(&self.group).await
        } else if !wanted && running {
            log::info!("stopping the direct Wi-Fi group");
            self.systemd.stop(&self.group).await
        } else {
            Ok(())
        }
    }
}
