use std::future;

use futures_util::StreamExt;

use crate::util::objmgr;

const NETWORKD: &str = "org.freedesktop.network1";
const NETWORKD_PATH: &str = "/org/freedesktop/network1";
const NETWORKD_MANAGER: &str = "org.freedesktop.network1.Manager";
const ONLINE_STATE: &str = "OnlineState";
const ONLINE: &str = "online";

pub(super) async fn came_online() {
    if let Err(error) = online_again().await {
        log::warn!("networkd's online state: {error}");
        future::pending::<()>().await;
    }
}

async fn online_again() -> zbus::Result<()> {
    let connection = objmgr::system_bus().await?;
    let properties = zbus::fdo::PropertiesProxy::builder(&connection)
        .destination(NETWORKD)?
        .path(NETWORKD_PATH)?
        .build()
        .await?;
    let mut changes = properties.receive_properties_changed().await?;
    while let Some(change) = changes.next().await {
        let args = change.args()?;
        let online = args.interface_name().as_str() == NETWORKD_MANAGER
            && args
                .changed_properties()
                .get(ONLINE_STATE)
                .and_then(|state| <&str>::try_from(state).ok())
                == Some(ONLINE);
        if online {
            return Ok(());
        }
    }
    Err(zbus::Error::Failure(
        "the bus stopped sending networkd's changes".into(),
    ))
}
