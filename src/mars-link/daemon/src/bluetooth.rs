use std::collections::BTreeSet;
use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use mars_link_bluetooth::Bluetooth;
use mars_link_bluetooth::Options;
use mars_link_bluetooth::Outgoing;
use mars_link_bluetooth::Port;
use mars_link_core::DeviceView;
use mars_link_core::NodeHandle;
use mars_link_pointer::report::Report;
use mars_link_proto::PublicKey;
use serde_json::Value;
use tokio::sync::mpsc;
use zbus::Connection;
use zbus::object_server::SignalEmitter;

use crate::bus::LinkService;
use crate::bus::OBJECT_PATH;
use crate::packet::Packet;
use crate::universal::HidPort;
use crate::universal::Universal;

const STATE_FILE: &str = "bluetooth.json";
const CHECK_EVERY: Duration = Duration::from_secs(1);

#[derive(Clone)]
pub(crate) struct BluetoothRoute {
    bluetooth: Bluetooth,
    node: NodeHandle,
}

struct BluetoothHid {
    device: String,
    port: Port,
}

impl HidPort for BluetoothHid {
    fn send(&self, report: &Report) -> io::Result<()> {
        if self.port.send(&self.device, report) {
            Ok(())
        } else {
            Err(io::Error::from(io::ErrorKind::NotConnected))
        }
    }

    fn keyboard(&self, present: bool) -> io::Result<()> {
        self.port.here(&self.device, present);
        Ok(())
    }
}

pub(crate) async fn start(
    pointer_sharing: bool,
    system: Option<&Connection>,
    node: &NodeHandle,
    state_dir: &Path,
) -> Option<BluetoothRoute> {
    if !pointer_sharing {
        return None;
    }
    let options = Options {
        state_path: state_dir.join(STATE_FILE),
        presence: node.presence_id().to_string(),
    };
    let (bluetooth, outgoing) = Bluetooth::start(system?.clone(), options)
        .await
        .inspect_err(|error| log::warn!("no Bluetooth keyboard and mouse: {error}"))
        .ok()?;
    tokio::spawn(send_out(node.clone(), outgoing));
    Some(BluetoothRoute {
        bluetooth,
        node: node.clone(),
    })
}

async fn send_out(node: NodeHandle, mut outgoing: mpsc::UnboundedReceiver<Outgoing>) {
    while let Some(Outgoing { device, kind, body }) = outgoing.recv().await {
        let Ok(peer) = device.parse::<PublicKey>() else {
            continue;
        };
        if node
            .send(peer, Packet::new(kind, body).to_bytes())
            .await
            .is_err()
        {
            return;
        }
    }
}

impl BluetoothRoute {
    pub(crate) fn reachable(&self, device: &str) -> bool {
        self.bluetooth.reachable().borrow().contains(device)
    }

    pub(crate) fn paired(&self, device: &str) -> bool {
        self.bluetooth.paired().contains(device)
    }

    pub(crate) fn sound(&self) -> BTreeSet<String> {
        self.bluetooth.sound()
    }

    pub(crate) fn allow_sound(&self, device: &str, on: bool) -> bool {
        self.bluetooth.allow_sound(device, on)
    }

    pub(crate) fn on_linked(&self, peer: PublicKey) {
        self.hello(peer, false);
    }

    pub(crate) fn ask_to_pair(&self, peer: PublicKey) -> bool {
        self.hello(peer, true)
    }

    fn hello(&self, peer: PublicKey, ask: bool) -> bool {
        let Some(body) = self.bluetooth.hello(&peer.to_string(), ask) else {
            return false;
        };
        let node = self.node.clone();
        tokio::spawn(async move {
            let packet = Packet::new(mars_link_bluetooth::HELLO, body);
            node.send(peer, packet.to_bytes()).await.ok();
        });
        true
    }

    pub(crate) fn on_packet(&self, device: &str, kind: &str, body: &Value) -> bool {
        self.bluetooth.on_packet(device, kind, body)
    }

    pub(crate) fn forget(&self, device: &str) {
        self.bluetooth.forget(device);
    }
}

pub(crate) fn follow(
    route: Option<&BluetoothRoute>,
    bus: &Connection,
    universal: Option<Universal>,
) {
    if let Some(route) = route {
        tokio::spawn(follow_reach(route.clone(), bus.clone(), universal));
    }
}

async fn follow_reach(route: BluetoothRoute, bus: Connection, universal: Option<Universal>) {
    let emitter = SignalEmitter::new(&bus, OBJECT_PATH).expect("the object path is valid");
    let mut reachable = route.bluetooth.reachable();
    let mut paired = route.bluetooth.paired();
    let mut ports: HashMap<String, Arc<dyn HidPort>> = HashMap::new();
    let mut tick = tokio::time::interval(CHECK_EVERY);
    loop {
        tokio::select! {
            changed = reachable.changed() => {
                if changed.is_err() {
                    return;
                }
                LinkService::pointers_changed(&emitter).await.ok();
            }
            _ = tick.tick() => {}
        }
        let Ok(devices) = route.node.devices().await else {
            return;
        };
        let linked: BTreeSet<String> = devices
            .into_iter()
            .filter(DeviceView::is_linked)
            .map(|device| device.key)
            .collect();
        route.bluetooth.linked(linked);
        let now_paired = route.bluetooth.paired();
        if now_paired != paired {
            paired = now_paired;
            LinkService::pointers_changed(&emitter).await.ok();
        }
        if let Some(universal) = &universal {
            let now = reachable.borrow().clone();
            offer_ports(&route, universal, &mut ports, &now);
        }
    }
}

fn offer_ports(
    route: &BluetoothRoute,
    universal: &Universal,
    ports: &mut HashMap<String, Arc<dyn HidPort>>,
    reachable: &BTreeSet<String>,
) {
    for device in reachable {
        let port = ports.entry(device.clone()).or_insert_with(|| {
            Arc::new(BluetoothHid {
                device: device.clone(),
                port: route.bluetooth.port(),
            })
        });
        universal.offer_port(device, Arc::clone(port));
    }
    for (device, port) in ports.iter() {
        if !reachable.contains(device) {
            universal.withdraw_port(device, port);
        }
    }
}
