use mars_link_core::NodeHandle;
use mars_link_core::Notice;
use mars_link_core::Notices;
use mars_link_core::Stopped;
use mars_link_core::Via;
use mars_link_proto::PublicKey;
use serde::Serialize;
use std::time::Duration;
use std::time::SystemTime;

use tokio::sync::watch;
use tokio::time;
use zbus::Connection;
use zbus::fdo;
use zbus::interface;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::Type;

use crate::displays::DisplayRow;
use crate::displays::Displays;
use crate::features::Features;
use crate::files::FileTransfers;
use crate::files::TransferRow;
use crate::packet::PING;
use crate::packet::Packet;
use crate::pairing_request::Asker;
use crate::pointers::PlaceRow;
use crate::pointers::PointerRow;
use crate::pointers::Pointers;
use crate::pointers::ScreenRow;
use crate::reach::Reach;
use crate::setup::Setup;
use crate::setup::SetupStatus;
use crate::sound::Sound;
use crate::sound::SoundRow;
use crate::sound::TogetherRow;

pub(crate) const BUS_NAME: &str = "org.mars.Link";
pub(crate) const OBJECT_PATH: &str = "/org/mars/Link";
const SETUP_SIGNAL_GAP: Duration = Duration::from_millis(250);

#[derive(Serialize, Type)]
struct DeviceRow {
    key: String,
    name: String,
    via: String,
    address: String,
}

pub(crate) struct LinkService {
    pub(crate) node: NodeHandle,
    pub(crate) reach: Reach,
    pub(crate) setup: Setup,
    pub(crate) pointers: Pointers,
    pub(crate) files: FileTransfers,
    pub(crate) displays: Displays,
    pub(crate) sound: Sound,
}

#[interface(name = "org.mars.Link1")]
impl LinkService {
    async fn devices(&self) -> fdo::Result<Vec<DeviceRow>> {
        let devices = self.node.devices().await.map_err(stopping)?;
        Ok(devices
            .into_iter()
            .map(|device| {
                let via = device.via.map_or("", Via::as_str).to_owned();
                DeviceRow {
                    key: device.key,
                    name: device.name,
                    via,
                    address: device.address,
                }
            })
            .collect())
    }

    async fn start_pairing(&self) -> fdo::Result<String> {
        self.reach.open_for_pairing();
        let code = self
            .node
            .start_pairing()
            .await
            .map_err(stopping)?
            .map_err(|reason| fdo::Error::Failed(reason.to_string()))?;
        self.setup.pairing_opened(code.clone());
        Ok(code)
    }

    async fn start_setup(&self) -> fdo::Result<String> {
        self.setup
            .start()
            .await
            .map_err(|reason| fdo::Error::Failed(reason.to_string()))
    }

    fn stop_setup(&self) {
        self.setup.stop();
    }

    fn setup(&self) -> SetupStatus {
        self.setup.status()
    }

    async fn answer_pairing(&self, accept: bool) -> fdo::Result<bool> {
        self.node.answer_pairing(accept).await.map_err(stopping)
    }

    async fn cancel_pairing(&self) -> fdo::Result<()> {
        self.node.cancel_pairing().await.map_err(stopping)
    }

    async fn pairing_closes_at(&self) -> fdo::Result<u64> {
        let closes_at = self.node.pairing_closes_at().await.map_err(stopping)?;
        Ok(closes_at
            .and_then(|at| at.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map_or(0, |since| since.as_secs()))
    }

    async fn forget(&self, device: &str) -> fdo::Result<bool> {
        let key = device_key(device)?;
        self.pointers.forget(device);
        self.displays.forget(device);
        self.sound.forget(key);
        self.node.forget(key).await.map_err(stopping)
    }

    fn pair_bluetooth(&self, device: &str) -> fdo::Result<bool> {
        let key = device_key(device)?;
        Ok(self
            .pointers
            .bluetooth()
            .is_some_and(|bluetooth| bluetooth.ask_to_pair(key)))
    }

    async fn pointers(&self) -> fdo::Result<Vec<PointerRow>> {
        self.pointers.rows(&self.node).await.map_err(stopping)
    }

    fn place_pointers(&self, places: Vec<PlaceRow>) {
        self.pointers.place(places);
        self.displays.placed();
    }

    async fn set_display(&self, device: &str, on: bool) -> fdo::Result<()> {
        device_key(device)?;
        self.displays
            .set(device, on)
            .await
            .map_err(fdo::Error::Failed)
    }

    fn displays(&self) -> Vec<DisplayRow> {
        self.displays.rows()
    }

    #[zbus(signal)]
    pub(crate) async fn displays_changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    fn sound(&self) -> Vec<SoundRow> {
        self.sound.rows()
    }

    fn together(&self) -> TogetherRow {
        self.sound.together()
    }

    async fn set_together(&self, sinks: Vec<String>, description: String) -> fdo::Result<()> {
        self.sound
            .set_together(sinks, description)
            .await
            .map_err(fdo::Error::Failed)
    }

    #[zbus(signal)]
    pub(crate) async fn sound_changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    fn pointer_on(&self) -> String {
        self.pointers.holder().unwrap_or_default()
    }

    fn pointer_sharing(&self) -> bool {
        self.pointers.sharing()
    }

    fn set_pointer_sharing(&self, on: bool) {
        self.pointers.set_sharing(on);
    }

    async fn ping(&self, device: &str) -> fdo::Result<bool> {
        let packet = Packet::new(PING, serde_json::json!({}));
        self.node
            .send(device_key(device)?, packet.to_bytes())
            .await
            .map_err(stopping)
    }

    async fn send_files(&self, device: &str, paths: Vec<String>) -> fdo::Result<u64> {
        self.files
            .send(device, paths)
            .await
            .map(|transfer| transfer.0)
            .map_err(|refused| fdo::Error::Failed(refused.to_string()))
    }

    fn cancel_transfer(&self, transfer: u64) -> bool {
        self.files.cancel(transfer)
    }

    fn transfers(&self) -> Vec<TransferRow> {
        self.files.rows()
    }

    #[zbus(signal)]
    pub(crate) async fn transfer_changed(
        emitter: &SignalEmitter<'_>,
        transfer: &TransferRow,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn devices_changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn pairing_request(
        emitter: &SignalEmitter<'_>,
        name: &str,
        device: &str,
        model: &str,
        screen: &ScreenRow,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn pairing_ended(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn pairing_code_changed(emitter: &SignalEmitter<'_>, code: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn setup_changed(emitter: &SignalEmitter<'_>, status: &SetupStatus) -> zbus::Result<()>;

    #[zbus(signal)]
    pub(crate) async fn pointers_changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    pub(crate) async fn pointer_moved(
        emitter: &SignalEmitter<'_>,
        device: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    pub(crate) async fn pinged(emitter: &SignalEmitter<'_>, device: &str) -> zbus::Result<()>;
}

pub(crate) async fn signal_notices(
    bus: Connection,
    mut notices: Notices,
    features: Features,
    reach: Reach,
    setup: Setup,
) {
    let emitter = SignalEmitter::new(&bus, OBJECT_PATH).expect("the object path is valid");
    while let Some(notice) = notices.recv().await {
        let sent = match notice {
            Notice::DevicesChanged => {
                reach.devices_changed();
                features.devices_changed();
                setup.devices_changed().await;
                LinkService::pointers_changed(&emitter).await.ok();
                LinkService::devices_changed(&emitter).await
            }
            Notice::PairingRequest {
                name,
                device,
                description,
            } => {
                let asker = Asker::described(&description);
                let key = device.to_string();
                LinkService::pairing_request(&emitter, &name, &key, &asker.model, &asker.screen)
                    .await
            }
            Notice::PairingEnded => {
                reach.pairing_ended();
                match setup.pairing_ended().await {
                    Some(code) => LinkService::pairing_code_changed(&emitter, &code).await,
                    None => LinkService::pairing_ended(&emitter).await,
                }
            }
            Notice::PairingCodeChanged { code } => {
                setup.pairing_opened(code.clone());
                LinkService::pairing_code_changed(&emitter, &code).await
            }
            Notice::Message { peer, message } => {
                features.on_message(&emitter, peer, &message).await
            }
        };
        if let Err(error) = sent {
            log::debug!("a D-Bus signal was not sent: {error}");
        }
    }
}

pub(crate) async fn signal_setup(bus: Connection, mut changes: watch::Receiver<SetupStatus>) {
    let emitter = SignalEmitter::new(&bus, OBJECT_PATH).expect("the object path is valid");
    while changes.changed().await.is_ok() {
        let status = changes.borrow_and_update().clone();
        if let Err(error) = LinkService::setup_changed(&emitter, &status).await {
            log::debug!("a D-Bus signal was not sent: {error}");
        }
        time::sleep(SETUP_SIGNAL_GAP).await;
    }
}

fn device_key(device: &str) -> fdo::Result<PublicKey> {
    device
        .parse()
        .map_err(|_| fdo::Error::InvalidArgs(format!("not a device key: {device}")))
}

fn stopping(_: Stopped) -> fdo::Error {
    fdo::Error::Failed("mars-link is stopping".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_keep_the_tuple_signatures_clients_read() {
        assert_eq!(
            DeviceRow::SIGNATURE,
            <(String, String, String, String)>::SIGNATURE
        );
        assert_eq!(
            DisplayRow::SIGNATURE,
            <(String, bool, String, String)>::SIGNATURE
        );
    }
}
