mod bluez;
pub mod gatt;
pub mod pairing;
pub mod port;
pub mod routes;
mod shared;
pub mod state;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use serde_json::Value;
use tokio::sync::mpsc;
use tokio::sync::watch;
use zbus::Connection;

pub use crate::bluez::ADVERTISING;
pub use crate::bluez::BLUEZ;
pub use crate::bluez::adapter_with;
pub use crate::bluez::tolerate_repeats;
use crate::pairing::Opening;
pub use crate::port::Port;
pub use crate::shared::Outgoing;
use crate::shared::Shared;

pub const HELLO: &str = "mars.bluetooth";
pub const STATE: &str = "mars.bluetooth.state";
pub const PAIR: &str = "mars.bluetooth.pair";
pub const HERE: &str = "mars.pointer.here";
pub const RECEIVED: &[&str] = &[STATE, PAIR];
pub const SENT: &[&str] = &[HELLO, HERE];

pub struct Options {
    pub state_path: PathBuf,
    pub presence: String,
}

#[derive(Clone)]
pub struct Bluetooth {
    shared: Arc<Shared>,
}

impl Bluetooth {
    pub async fn start(
        system: Connection,
        options: Options,
    ) -> zbus::Result<(Bluetooth, mpsc::UnboundedReceiver<Outgoing>)> {
        let (shared, channels) = Shared::new(options.state_path);
        bluez::app::export(&system, &shared).await?;
        bluez::advert::export(&system, options.presence).await?;
        system
            .object_server()
            .at(
                bluez::AGENT_PATH,
                bluez::agent::Agent {
                    shared: Arc::clone(&shared),
                },
            )
            .await?;
        tokio::spawn(bluez::follow::run(
            system,
            Arc::clone(&shared),
            channels.broadcasts,
        ));
        Ok((Bluetooth { shared }, channels.outgoing))
    }

    #[must_use]
    pub fn port(&self) -> Port {
        Port::new(Arc::clone(&self.shared))
    }

    #[must_use]
    pub fn reachable(&self) -> watch::Receiver<BTreeSet<String>> {
        self.shared.reachable()
    }

    #[must_use]
    pub fn paired(&self) -> BTreeSet<String> {
        self.shared
            .hub()
            .routes
            .owners()
            .values()
            .cloned()
            .collect()
    }

    #[must_use]
    pub fn sound(&self) -> BTreeSet<String> {
        self.shared.hub().saved.sound.clone()
    }

    #[must_use]
    pub fn allow_sound(&self, device: &str, on: bool) -> bool {
        let mut hub = self.shared.hub();
        if !hub.routes.owners().values().any(|owner| owner == device) {
            return false;
        }
        let changed = if on {
            hub.saved.sound.insert(device.to_owned())
        } else {
            hub.saved.sound.remove(device)
        };
        if changed {
            log::info!(
                "{device}'s sound over Bluetooth is {}",
                if on { "allowed" } else { "refused" }
            );
            self.shared.save(&mut hub);
        }
        self.shared.changed(&hub);
        true
    }

    pub fn linked(&self, devices: BTreeSet<String>) {
        let unseen: Vec<String> = {
            let mut hub = self.shared.hub();
            hub.greeted.retain(|device| devices.contains(device));
            let unseen = devices.difference(&hub.greeted).cloned().collect();
            if hub.linked != devices {
                hub.linked = devices;
                self.shared.changed(&hub);
            }
            unseen
        };
        for device in unseen {
            if let Some(body) = self.shared.hello(&device, false) {
                self.shared.send(&device, HELLO, body);
            }
        }
    }

    #[must_use]
    pub fn hello(&self, device: &str, ask: bool) -> Option<Value> {
        self.shared.hello(device, ask)
    }

    pub fn on_packet(&self, device: &str, kind: &str, body: &Value) -> bool {
        match kind {
            PAIR => self.pair(device, body),
            STATE => {
                let seen = body.get("input").and_then(Value::as_bool).unwrap_or(false);
                let mut hub = self.shared.hub();
                hub.routes.input_seen(device, seen);
                if let Some(bonded) = body.get("bonded").and_then(Value::as_bool) {
                    hub.routes.bond_told(device, bonded);
                }
                self.shared.changed(&hub);
            }
            _ => return false,
        }
        true
    }

    fn pair(&self, device: &str, body: &Value) {
        let now = Instant::now();
        let passkey = body
            .get("passkey")
            .and_then(Value::as_u64)
            .and_then(|passkey| u32::try_from(passkey).ok());
        let mut hub = self.shared.hub();
        match passkey {
            None => {
                let needed = hub.routes.needs_pairing(device);
                match hub.pairings.expect(device, needed, now) {
                    Opening::Opened => {
                        log::info!("{device} asked to pair over Bluetooth");
                        self.shared.changed(&hub);
                    }
                    Opening::AlreadyOpen => {}
                    Opening::TooSoon => {
                        log::info!("{device} asked to pair over Bluetooth again too soon");
                    }
                    Opening::NotNeeded => {
                        log::info!("{device} asked to pair over Bluetooth but is bonded already");
                    }
                }
            }
            Some(passkey) => {
                if hub.pairings.passkey_told(device, passkey, now) {
                    self.shared.passkeys.notify_waiters();
                }
            }
        }
    }

    pub fn forget(&self, device: &str) {
        let mut hub = self.shared.hub();
        let address = hub.routes.disown(device);
        hub.saved.forget(device);
        if let Some(path) = address.and_then(|address| hub.path_of_address(&address)) {
            hub.await_claim(&path, Instant::now());
        }
        self.shared.save(&mut hub);
        self.shared.changed(&hub);
    }
}
