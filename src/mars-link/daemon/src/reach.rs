use std::future::Future;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::Duration;

use mars_link_core::DeviceView;
use mars_link_core::NodeHandle;
use mars_link_core::Via;
use tokio::sync::Mutex;
use tokio::sync::mpsc;
use tokio::time;

use crate::group_unit::GroupUnit;
use crate::marker::Marker;

const RECHECK: Duration = Duration::from_secs(30);
const WAKE_QUEUE: usize = 1;
const GROUP_NETWORK: [u8; 3] = [10, 42, 0];

#[derive(Clone)]
pub(crate) struct Reach {
    group: Option<GroupUnit>,
    pairing: Arc<AtomicBool>,
    setup_running: Arc<Mutex<bool>>,
    wake: mpsc::Sender<()>,
}

impl Reach {
    pub(crate) fn new(group: Option<GroupUnit>) -> (Self, mpsc::Receiver<()>) {
        let (wake, woken) = mpsc::channel(WAKE_QUEUE);
        let reach = Self {
            group,
            pairing: Arc::new(AtomicBool::new(false)),
            setup_running: Arc::new(Mutex::new(false)),
            wake,
        };
        (reach, woken)
    }

    pub(crate) fn devices_changed(&self) {
        self.wake.try_send(()).ok();
    }

    pub(crate) fn open_for_pairing(&self) {
        self.pairing.store(true, Ordering::Relaxed);
        self.wake.try_send(()).ok();
    }

    pub(crate) async fn hand_over_to_setup<T>(
        &self,
        start: impl Future<Output = zbus::Result<T>>,
    ) -> zbus::Result<T> {
        let mut setup_running = self.setup_running.lock().await;
        *setup_running = true;
        let started = start.await;
        if started.is_err() {
            *setup_running = false;
            drop(setup_running);
            self.wake.try_send(()).ok();
        }
        started
    }

    pub(crate) async fn take_back_from_setup(&self) {
        *self.setup_running.lock().await = false;
        self.wake.try_send(()).ok();
    }

    pub(crate) async fn shut_down(&self) {
        if let Some(group) = &self.group
            && let Err(error) = group.set(false).await
        {
            log::warn!("the direct Wi-Fi group stays up: {error}");
        }
    }

    pub(crate) fn pairing_ended(&self) {
        self.pairing.store(false, Ordering::Relaxed);
        self.wake.try_send(()).ok();
    }
}

pub(crate) async fn follow(
    reach: Reach,
    node: NodeHandle,
    marker: Option<Marker>,
    mut woken: mpsc::Receiver<()>,
) {
    loop {
        let Ok(devices) = node.devices().await else {
            return;
        };
        let pairing = reach.pairing.load(Ordering::Relaxed);
        let unreached = devices
            .iter()
            .any(|device| device.via != Some(Via::Network));
        let through_group = devices.iter().any(linked_through_group);
        let setup_running = reach.setup_running.lock().await;
        let group_wanted = !*setup_running && (pairing || unreached || through_group);
        if let Some(group) = &reach.group
            && let Err(error) = group.set(group_wanted).await
        {
            log::warn!("the direct Wi-Fi group: {error}");
        }
        drop(setup_running);
        if let Some(marker) = &marker
            && let Err(error) = marker.set(pairing || unreached).await
        {
            log::debug!("the Bluetooth marker: {error}");
        }
        tokio::select! {
            woke = woken.recv() => if woke.is_none() { return },
            () = time::sleep(RECHECK) => {}
        }
    }
}

pub(crate) fn linked_through_group(device: &DeviceView) -> bool {
    device.via == Some(Via::Network)
        && device
            .address
            .parse::<Ipv4Addr>()
            .is_ok_and(|address| address.octets()[..3] == GROUP_NETWORK)
}
