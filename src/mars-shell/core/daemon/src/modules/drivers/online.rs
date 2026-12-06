use futures_util::StreamExt;
use tokio::sync::mpsc;
use zbus::fdo::PropertiesProxy;
use zbus::names::InterfaceName;
use zbus::zvariant::OwnedValue;

use crate::util::objmgr;

const NETWORKD: &str = "org.freedesktop.network1";
const NETWORKD_PATH: &str = "/org/freedesktop/network1";
const NETWORKD_MANAGER: &str = "org.freedesktop.network1.Manager";
const ONLINE_STATE: &str = "OnlineState";
const OFFLINE: &str = "offline";

pub(super) async fn report_online(online: mpsc::UnboundedSender<bool>) {
    if let Err(error) = reported(&online).await {
        log::info!("drivers: networkd's online state: {error}");
        online.send(true).ok();
    }
}

async fn reported(online: &mpsc::UnboundedSender<bool>) -> zbus::Result<()> {
    let connection = objmgr::system_bus().await?;
    let properties = PropertiesProxy::builder(&connection)
        .destination(NETWORKD)?
        .path(NETWORKD_PATH)?
        .build()
        .await?;
    let mut changes = properties.receive_properties_changed().await?;
    let state = properties
        .get(
            InterfaceName::from_static_str_unchecked(NETWORKD_MANAGER),
            ONLINE_STATE,
        )
        .await?;
    online.send(is_online(&state)).ok();
    while let Some(change) = changes.next().await {
        let args = change.args()?;
        if args.interface_name().as_str() != NETWORKD_MANAGER {
            continue;
        }
        if let Some(state) = args.changed_properties().get(ONLINE_STATE) {
            online
                .send(<&str>::try_from(state).ok() != Some(OFFLINE))
                .ok();
        }
    }
    Err(zbus::Error::Failure(
        "the bus stopped sending networkd's changes".into(),
    ))
}

fn is_online(state: &OwnedValue) -> bool {
    <&str>::try_from(state).ok() != Some(OFFLINE)
}
