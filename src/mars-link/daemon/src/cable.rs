use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;
use std::time::Instant;

use futures_lite::StreamExt;
use mars_link_core::NodeHandle;
use mars_link_proto::PublicKey;
use nusb::DeviceInfo;
use nusb::hotplug::HotplugEvent;
use tokio::sync::mpsc;
use tokio::time;

use crate::accessory;
use crate::accessory::Opened;
use crate::devices::Devices;
use crate::state_files::read_json;
use crate::state_files::write_private_json;
use crate::universal::Universal;

const CABLES_FILE: &str = "cables.json";
const PLUGGED_WINDOW: Duration = Duration::from_secs(15);
const LINKED_QUEUE: usize = 4;
const REOPEN_PAUSE: Duration = Duration::from_millis(500);

struct Cables {
    node: NodeHandle,
    path: PathBuf,
    known: HashMap<String, PublicKey>,
    recent: Vec<(DeviceInfo, Instant)>,
    expecting_until: Option<Instant>,
    switched: Option<String>,
    linked: mpsc::Sender<(String, PublicKey)>,
    universal: Option<Universal>,
}

pub(crate) async fn watch(
    node: NodeHandle,
    state_dir: PathBuf,
    mut plugged: mpsc::Receiver<()>,
    universal: Option<Universal>,
    devices: Devices,
) {
    let (forgetting, mut forgotten) = mpsc::unbounded_channel();
    devices.on_forget(move |device| {
        if let Ok(peer) = device.parse::<PublicKey>() {
            forgetting.send(peer).ok();
        }
    });
    let mut hotplug = match nusb::watch_devices() {
        Ok(hotplug) => hotplug,
        Err(error) => {
            log::error!("can't watch USB devices: {error}");
            return;
        }
    };
    let (linked, mut on_linked) = mpsc::channel(LINKED_QUEUE);
    let mut cables = Cables::load(node, state_dir.join(CABLES_FILE), linked);
    cables.universal = universal;
    if let Ok(present) = nusb::list_devices().await {
        for info in present {
            cables.on_connected(info, false).await;
        }
    }
    loop {
        tokio::select! {
            event = hotplug.next() => match event {
                Some(HotplugEvent::Connected(info)) => cables.on_connected(info, true).await,
                Some(HotplugEvent::Disconnected(_)) => {}
                None => return,
            },
            Some(()) = plugged.recv() => cables.on_plugged(),
            Some((serial, peer)) = on_linked.recv() => cables.remember(serial, peer),
            Some(peer) = forgotten.recv() => cables.forget(peer),
        }
    }
}

impl Cables {
    fn load(node: NodeHandle, path: PathBuf, linked: mpsc::Sender<(String, PublicKey)>) -> Self {
        let stored: HashMap<String, String> = read_json(&path)
            .inspect_err(|error| log::warn!("{}: {error}", path.display()))
            .ok()
            .flatten()
            .unwrap_or_default();
        let known = stored
            .into_iter()
            .filter_map(|(serial, key)| Some((serial, key.parse().ok()?)))
            .collect();
        Self {
            node,
            path,
            known,
            recent: Vec::new(),
            expecting_until: None,
            switched: None,
            linked,
            universal: None,
        }
    }

    async fn on_connected(&mut self, info: DeviceInfo, fresh: bool) {
        if accessory::is_accessory(&info) {
            let serial = self
                .switched
                .take()
                .or_else(|| info.serial_number().map(str::to_owned));
            tokio::spawn(link(
                self.node.clone(),
                info,
                serial,
                self.linked.clone(),
                self.universal.clone(),
            ));
            return;
        }
        if !accessory::may_be_android(&info) {
            return;
        }
        let expected = self
            .expecting_until
            .is_some_and(|until| Instant::now() < until);
        if expected || self.is_paired_cable(&info).await {
            self.expecting_until = None;
            self.switch(info);
        } else if fresh {
            self.recent.push((info, Instant::now()));
        }
    }

    fn on_plugged(&mut self) {
        let now = Instant::now();
        self.recent
            .retain(|(_, seen)| now.duration_since(*seen) < PLUGGED_WINDOW);
        match self.recent.pop() {
            Some((info, _)) => self.switch(info),
            None => self.expecting_until = Some(now + PLUGGED_WINDOW),
        }
    }

    async fn is_paired_cable(&self, info: &DeviceInfo) -> bool {
        let Some(peer) = info
            .serial_number()
            .and_then(|serial| self.known.get(serial))
        else {
            return false;
        };
        self.node
            .device(&peer.to_string())
            .await
            .is_ok_and(|device| device.is_some())
    }

    fn switch(&mut self, info: DeviceInfo) {
        self.switched = info.serial_number().map(str::to_owned);
        let laptop = self.node.public_key();
        tokio::spawn(async move {
            match accessory::switch(&info, laptop).await {
                Ok(()) => log::info!(
                    "asked {:?} to switch to accessory mode",
                    info.product_string()
                ),
                Err(error) => log::info!("{:?} did not switch: {error}", info.product_string()),
            }
        });
    }

    fn remember(&mut self, serial: String, peer: PublicKey) {
        if self.known.get(&serial) == Some(&peer) {
            return;
        }
        self.known.insert(serial, peer);
        self.save();
    }

    fn forget(&mut self, peer: PublicKey) {
        let before = self.known.len();
        self.known.retain(|_, known| *known != peer);
        if self.known.len() != before {
            self.save();
        }
    }

    fn save(&self) {
        let stored: HashMap<&str, String> = self
            .known
            .iter()
            .map(|(serial, peer)| (serial.as_str(), peer.to_string()))
            .collect();
        if let Err(error) = write_private_json(&self.path, &stored) {
            log::warn!("{}: {error}", self.path.display());
        }
    }
}

async fn link(
    node: NodeHandle,
    info: DeviceInfo,
    serial: Option<String>,
    linked: mpsc::Sender<(String, PublicKey)>,
    universal: Option<Universal>,
) {
    loop {
        let Opened {
            carrier,
            released,
            device,
        } = match accessory::open(&info).await {
            Ok(opened) => opened,
            Err(error) => {
                log::warn!("can't open the USB accessory: {error}");
                return;
            }
        };
        match node.accept_cable(carrier).await {
            Ok(Ok(peer)) => {
                log::info!("{peer} is on the cable");
                if let Some(serial) = &serial {
                    linked.send((serial.clone(), peer)).await.ok();
                }
                let key = peer.to_string();
                if let Some(universal) = &universal {
                    universal.cable_linked(&key, device.clone());
                }
                released.await.ok();
                if let Some(universal) = &universal {
                    universal.cable_unlinked(&key, &device).await;
                }
            }
            Ok(Err(error)) => log::info!("the device on the cable did not link: {error}"),
            Err(_) => return,
        }
        if !still_plugged(&info).await {
            return;
        }
        time::sleep(REOPEN_PAUSE).await;
    }
}

async fn still_plugged(info: &DeviceInfo) -> bool {
    nusb::list_devices()
        .await
        .is_ok_and(|mut present| present.any(|device| device.id() == info.id()))
}
