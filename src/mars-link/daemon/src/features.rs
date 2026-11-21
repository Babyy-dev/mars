use mars_link_core::NodeHandle;
use mars_link_proto::PublicKey;
use serde_json::Value;
use serde_json::json;
use tokio::sync::mpsc;
use zbus::Connection;
use zbus::object_server::SignalEmitter;

use crate::bus::LinkService;
use crate::clipboard::Clipboard;
use crate::desktop_notice;
use crate::displays::Displays;
use crate::files::FileTransfers;
use crate::media::Media;
use crate::packet::CABLE_PLUGGED;
use crate::packet::CAPABILITIES;
use crate::packet::CLIPBOARD;
use crate::packet::CLIPBOARD_CONNECT;
use crate::packet::DISPLAY;
use crate::packet::MPRIS_REQUEST;
use crate::packet::PING;
use crate::packet::Packet;
use crate::packet::RECEIVED;
use crate::packet::SENT;
use crate::pointers::Pointers;
use crate::sound::Sound;

const PING_TEXT: &str = "Ping";
const APP_VERSION: &str = "appVersion";

pub(crate) struct FeatureParts {
    pub(crate) node: NodeHandle,
    pub(crate) plugged: mpsc::Sender<()>,
    pub(crate) media: Media,
    pub(crate) clipboard: Option<Clipboard>,
    pub(crate) pointers: Pointers,
    pub(crate) files: FileTransfers,
    pub(crate) displays: Displays,
    pub(crate) sound: Sound,
}

pub(crate) struct Features {
    node: NodeHandle,
    plugged: mpsc::Sender<()>,
    media: Media,
    clipboard: Option<Clipboard>,
    pointers: Pointers,
    files: FileTransfers,
    displays: Displays,
    sound: Sound,
}

impl Features {
    pub(crate) fn new(parts: FeatureParts) -> Self {
        Self {
            node: parts.node,
            plugged: parts.plugged,
            media: parts.media,
            clipboard: parts.clipboard,
            pointers: parts.pointers,
            files: parts.files,
            displays: parts.displays,
            sound: parts.sound,
        }
    }

    pub(crate) fn devices_changed(&self) {
        self.displays.devices_changed();
        self.sound.devices_changed();
    }

    pub(crate) async fn on_message(
        &self,
        emitter: &SignalEmitter<'_>,
        peer: PublicKey,
        message: &[u8],
    ) -> zbus::Result<()> {
        if self.files.on_message(peer, message) || self.sound.on_record(peer, message) {
            return Ok(());
        }
        let Ok(packet) = serde_json::from_slice::<Packet>(message) else {
            log::debug!("{peer} sent something that is not a packet");
            return Ok(());
        };
        match packet.kind.as_str() {
            CAPABILITIES => self.linked(peer, &packet.body).await,
            PING => {
                tokio::spawn(show_ping(
                    emitter.connection().clone(),
                    self.node.clone(),
                    peer,
                ));
                LinkService::pinged(emitter, &peer.to_string()).await?;
            }
            CABLE_PLUGGED => {
                self.plugged.try_send(()).ok();
            }
            MPRIS_REQUEST => self.media.request(peer, packet.body),
            CLIPBOARD | CLIPBOARD_CONNECT => {
                if let Some(clipboard) = &self.clipboard {
                    clipboard.on_packet(&packet);
                }
            }
            DISPLAY => {
                if self.pointers.display_told(&peer.to_string(), packet.body) {
                    self.displays.screen_told(peer);
                    LinkService::pointers_changed(emitter).await?;
                }
            }
            kind if self.displays.on_packet(peer, kind, &packet.body) => {}
            kind if self.sound.on_packet(peer, kind, &packet.body) => {}
            kind if self.pointers.bluetooth().is_some_and(|bluetooth| {
                bluetooth.on_packet(&peer.to_string(), kind, &packet.body)
            }) => {}
            other => log::debug!("{peer} sent {other}, which nothing here handles"),
        }
        Ok(())
    }

    async fn linked(&self, peer: PublicKey, capabilities_told: &Value) {
        self.send(peer, &capabilities()).await;
        if let Some(clipboard) = &self.clipboard {
            clipboard.on_linked(peer).await;
        }
        let version = capabilities_told.get(APP_VERSION).and_then(Value::as_u64);
        self.files.offer_app_update(peer, version);
        if let Some(bluetooth) = self.pointers.bluetooth() {
            bluetooth.on_linked(peer);
        }
        self.displays.capabilities(peer, capabilities_told);
        self.sound.capabilities(peer, capabilities_told);
    }

    async fn send(&self, peer: PublicKey, packet: &Packet) {
        if self.node.send(peer, packet.to_bytes()).await.is_err() {
            log::debug!("{} was not sent: mars-link is stopping", packet.kind);
        }
    }
}

fn capabilities() -> Packet {
    Packet::new(
        CAPABILITIES,
        json!({ "incomingCapabilities": RECEIVED, "outgoingCapabilities": SENT }),
    )
}

async fn show_ping(bus: Connection, node: NodeHandle, peer: PublicKey) {
    let key = peer.to_string();
    let Ok(devices) = node.devices().await else {
        return;
    };
    let Some(device) = devices.into_iter().find(|device| device.key == key) else {
        return;
    };
    if let Err(error) = desktop_notice::show(&bus, &device.name, PING_TEXT).await {
        log::warn!("the ping from {} was not shown: {error}", device.name);
    }
}
