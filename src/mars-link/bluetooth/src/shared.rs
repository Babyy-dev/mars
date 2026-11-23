use std::collections::BTreeSet;
use std::collections::HashMap;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::PoisonError;
use std::time::Duration;
use std::time::Instant;
use std::time::SystemTime;

use serde_json::Value;
use serde_json::json;
use tokio::sync::Notify;
use tokio::sync::mpsc;
use tokio::sync::watch;

use crate::gatt::ReportKind;
use crate::pairing::CLAIM_WAIT;
use crate::pairing::Pairings;
use crate::routes::Routes;
use crate::state::Saved;

#[derive(Debug, Clone, PartialEq)]
pub struct Outgoing {
    pub device: String,
    pub kind: &'static str,
    pub body: Value,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DeviceSeen {
    pub(crate) address: String,
    pub(crate) connected: bool,
    pub(crate) bonded: bool,
    pub(crate) trusted: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct AdapterSeen {
    pub(crate) path: String,
    pub(crate) address: String,
    pub(crate) alias: String,
}

#[derive(Default)]
pub(crate) struct Hub {
    pub(crate) routes: Routes,
    pub(crate) sockets: HashMap<(String, ReportKind), Arc<OwnedFd>>,
    pub(crate) pairings: Pairings,
    pub(crate) saved: Saved,
    pub(crate) devices: HashMap<String, DeviceSeen>,
    pub(crate) unclaimed: HashMap<String, Instant>,
    pub(crate) linked: BTreeSet<String>,
    pub(crate) adapter: Option<AdapterSeen>,
    pub(crate) registered: bool,
    pub(crate) greeted: BTreeSet<String>,
    pub(crate) sounding: BTreeSet<String>,
}

impl Hub {
    pub(crate) fn address_of_path(&self, path: &str) -> Option<String> {
        self.devices.get(path).map(|device| device.address.clone())
    }

    pub(crate) fn path_of_address(&self, address: &str) -> Option<String> {
        self.devices
            .iter()
            .find(|(_, device)| device.address == address)
            .map(|(path, _)| path.clone())
    }

    pub(crate) fn device_changed(&mut self, path: &str, seen: DeviceSeen) {
        self.routes.seen(&seen.address, seen.connected, seen.bonded);
        if !seen.connected {
            self.sockets
                .retain(|(address, _), _| *address != seen.address);
        }
        self.devices.insert(path.to_owned(), seen);
    }

    pub(crate) fn device_of(&self, object: &str) -> Option<String> {
        self.devices
            .keys()
            .find(|path| {
                object
                    .strip_prefix(path.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            })
            .cloned()
    }

    pub(crate) fn sound_allowed(&self, path: &str) -> bool {
        self.devices
            .get(path)
            .and_then(|device| self.routes.owners().get(&device.address))
            .is_none_or(|owner| self.saved.sound.contains(owner))
    }

    pub(crate) fn device_gone(&mut self, path: &str) -> bool {
        let prefix = format!("{path}/");
        self.sounding
            .retain(|transport| !transport.starts_with(&prefix));
        if let Some(device) = self.devices.remove(path) {
            self.routes.gone(&device.address);
            self.sockets
                .retain(|(address, _), _| *address != device.address);
        }
        self.claim_settled(path)
    }

    pub(crate) fn await_claim(&mut self, path: &str, deadline: Instant) {
        self.unclaimed.insert(path.to_owned(), deadline);
        let left = deadline.saturating_duration_since(Instant::now());
        self.saved
            .unclaimed
            .insert(path.to_owned(), unix_seconds(SystemTime::now() + left));
    }

    pub(crate) fn claim_settled(&mut self, path: &str) -> bool {
        self.unclaimed.remove(path);
        self.saved.unclaimed.remove(path).is_some()
    }

    fn restore_unclaimed(&mut self) {
        let (now, wall) = (Instant::now(), unix_seconds(SystemTime::now()));
        for (path, by) in &self.saved.unclaimed {
            let left = Duration::from_secs(by.saturating_sub(wall)).min(CLAIM_WAIT);
            self.unclaimed.insert(path.clone(), now + left);
        }
    }

    pub(crate) fn bluez_restarted(&mut self) {
        self.routes.bluez_restarted();
        self.sockets.clear();
        self.devices.clear();
        self.adapter = None;
        self.registered = false;
        self.greeted.clear();
        self.sounding.clear();
    }
}

fn unix_seconds(at: SystemTime) -> u64 {
    at.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

pub(crate) struct Shared {
    hub: Mutex<Hub>,
    reach: watch::Sender<BTreeSet<String>>,
    pub(crate) broadcasts: mpsc::Sender<(ReportKind, Vec<u8>)>,
    pub(crate) outgoing: mpsc::UnboundedSender<Outgoing>,
    pub(crate) passkeys: Notify,
    pub(crate) wake: Notify,
    pub(crate) state_path: PathBuf,
}

pub(crate) struct Channels {
    pub(crate) broadcasts: mpsc::Receiver<(ReportKind, Vec<u8>)>,
    pub(crate) outgoing: mpsc::UnboundedReceiver<Outgoing>,
}

const BROADCAST_QUEUE: usize = 64;

impl Shared {
    pub(crate) fn new(state_path: PathBuf) -> (Arc<Shared>, Channels) {
        let (broadcasts, broadcasts_rx) = mpsc::channel(BROADCAST_QUEUE);
        let (outgoing, outgoing_rx) = mpsc::unbounded_channel();
        let hub = Hub {
            saved: Saved::load(&state_path),
            ..Hub::default()
        };
        let mut routes = Routes::default();
        for (address, device) in &hub.saved.owners {
            routes.own(address, device);
        }
        let mut hub = Hub { routes, ..hub };
        hub.restore_unclaimed();
        let shared = Shared {
            hub: Mutex::new(hub),
            reach: watch::Sender::new(BTreeSet::new()),
            broadcasts,
            outgoing,
            passkeys: Notify::new(),
            wake: Notify::new(),
            state_path,
        };
        let channels = Channels {
            broadcasts: broadcasts_rx,
            outgoing: outgoing_rx,
        };
        (Arc::new(shared), channels)
    }

    pub(crate) fn hub(&self) -> MutexGuard<'_, Hub> {
        self.hub.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn changed(&self, hub: &Hub) {
        let reachable = hub.routes.reachable();
        self.reach.send_if_modified(|known| {
            let differs = *known != reachable;
            if differs {
                known.clone_from(&reachable);
            }
            differs
        });
        self.wake.notify_one();
    }

    pub(crate) fn save(&self, hub: &mut Hub) {
        hub.saved.owners = hub.routes.owners().clone();
        if let Err(error) = hub.saved.save(&self.state_path) {
            log::warn!("Bluetooth pairings were not saved: {error}");
        }
    }

    pub(crate) fn reachable(&self) -> watch::Receiver<BTreeSet<String>> {
        self.reach.subscribe()
    }

    pub(crate) fn hello(&self, device: &str, ask: bool) -> Option<Value> {
        let mut hub = self.hub();
        let adapter = hub.adapter.clone()?;
        if !hub.registered {
            return None;
        }
        let known = hub.saved.tokens.contains_key(device);
        let token = hub.saved.token(device);
        if !known {
            self.save(&mut hub);
        }
        hub.greeted.insert(device.to_owned());
        Some(json!({
            "address": adapter.address,
            "alias": adapter.alias,
            "token": token,
            "ask": ask,
        }))
    }

    pub(crate) fn send(&self, device: &str, kind: &'static str, body: Value) {
        let outgoing = Outgoing {
            device: device.to_owned(),
            kind,
            body,
        };
        if self.outgoing.send(outgoing).is_err() {
            log::debug!("{kind} for {device} dropped: nothing is sending any more");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOND: &str = "/org/bluez/hci0/dev_AA_AA_AA_AA_AA_01";

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mars-link-bt-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn a_bond_waiting_for_its_claim_is_still_removed_after_a_restart() {
        let dir = folder("unclaimed");
        let path = dir.join("bluetooth.json");
        let (shared, _channels) = Shared::new(path.clone());
        {
            let mut hub = shared.hub();
            hub.await_claim(BOND, Instant::now() + CLAIM_WAIT);
            hub.await_claim("/org/bluez/hci0/dev_AA_AA_AA_AA_AA_02", Instant::now());
            shared.save(&mut hub);
        }
        drop(shared);
        let (shared, _channels) = Shared::new(path.clone());
        let now = Instant::now();
        {
            let hub = shared.hub();
            assert_eq!(hub.unclaimed.len(), 2);
            let due = hub.unclaimed[BOND];
            assert!(due <= now + CLAIM_WAIT && due > now, "{:?}", due - now);
            assert!(hub.unclaimed["/org/bluez/hci0/dev_AA_AA_AA_AA_AA_02"] <= now);
        }
        {
            let mut hub = shared.hub();
            assert!(hub.claim_settled(BOND));
            assert!(hub.device_gone("/org/bluez/hci0/dev_AA_AA_AA_AA_AA_02"));
            hub.bluez_restarted();
            shared.save(&mut hub);
        }
        drop(shared);
        let (shared, _channels) = Shared::new(path);
        assert!(shared.hub().unclaimed.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_restart_of_bluetoothd_keeps_the_bonds_waiting_for_a_claim() {
        let dir = folder("restart");
        let (shared, _channels) = Shared::new(dir.join("bluetooth.json"));
        let mut hub = shared.hub();
        hub.await_claim(BOND, Instant::now() + CLAIM_WAIT);
        hub.bluez_restarted();
        assert!(hub.unclaimed.contains_key(BOND));
        drop(hub);
        std::fs::remove_dir_all(&dir).ok();
    }
}
