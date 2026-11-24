mod cable_hid;
mod driver;
mod hid;
mod portal;
mod reader;
mod sharing;

use std::collections::HashMap;
use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;
use std::time::Instant;

use mars_link_core::lock;
use mars_link_pointer::Event;
use mars_link_pointer::Pilot;
use mars_link_pointer::accessory_hid;
use mars_link_pointer::accessory_hid::AccessoryHid;
use mars_link_pointer::pilot::CaptureControl;
use mars_link_pointer::stall::StallGuard;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::mpsc::unbounded_channel;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time;
use zbus::Connection;
use zbus::object_server::SignalEmitter;

use crate::bus::LinkService;
use crate::bus::OBJECT_PATH;
use crate::universal::driver::Backlog;
use crate::universal::driver::Capture;
use crate::universal::driver::Driver;
use crate::universal::driver::Input;
use crate::universal::driver::Targets;
pub(crate) use crate::universal::hid::HidPort;
use crate::universal::hid::HidPorts;
use crate::universal::hid::HidSinks;
use crate::universal::portal::Command;
pub(crate) use crate::universal::sharing::Sharing;

pub(crate) const CAPTURE_SWITCH: &str = "MARS_LINK_CAPTURE";
pub(crate) const CAPTURE_LIMIT: &str = "MARS_LINK_CAPTURE_LIMIT";
const SWITCHED_OFF: &str = "off";
const LATCH_FILE: &str = "capture-stopped";
const LOOP_STALL_LIMIT: Duration = Duration::from_secs(3);
const CAP_GRACE: Duration = Duration::from_secs(2);
const STOP_LIMIT: Duration = Duration::from_secs(1);
const EXIT_CAPTURE_STOPPED: i32 = 3;

static STOPPING: AtomicBool = AtomicBool::new(false);

#[derive(Clone)]
pub(crate) struct Universal {
    inputs: mpsc::Sender<Input>,
    ports: HidPorts,
    holder: watch::Receiver<Option<String>>,
    sharing: Arc<Mutex<Sharing>>,
    latch: PathBuf,
    cable: Arc<Cable>,
}

struct Cable {
    hids: Mutex<CableHids>,
    changed: watch::Sender<()>,
}

impl Default for Cable {
    fn default() -> Self {
        Cable {
            hids: Mutex::default(),
            changed: watch::Sender::new(()),
        }
    }
}

#[derive(Default)]
struct CableHids {
    registering: HashMap<String, (u64, JoinHandle<()>)>,
    registered: HashSet<String>,
    started: u64,
}

pub(crate) struct Running {
    pub(crate) universal: Universal,
    portal: JoinHandle<()>,
}

struct PortalCapture {
    commands: UnboundedSender<Command>,
    latch: PathBuf,
}

impl CaptureControl for PortalCapture {
    fn release(&mut self, cursor: Option<(f64, f64)>) {
        self.commands.send(Command::Release(cursor)).ok();
    }
}

impl Capture for PortalCapture {
    fn arm(&mut self, targets: Targets) {
        self.commands.send(Command::Arm(targets)).ok();
    }

    fn abandon(&mut self, why: &str) {
        stop_everything(&self.latch, why);
    }
}

fn stop_everything(latch: &Path, why: &str) {
    if STOPPING.swap(true, Ordering::SeqCst) {
        loop {
            thread::park();
        }
    }
    log::error!("pointer sharing stopped the daemon: {why}");
    if let Err(error) = fs::write(latch, why) {
        log::error!("{}: {error}", latch.display());
    }
    process::exit(EXIT_CAPTURE_STOPPED);
}

fn capture_limit() -> Option<Duration> {
    let seconds = env::var(CAPTURE_LIMIT).ok()?;
    match seconds.trim().parse::<u64>() {
        Ok(seconds) if seconds > 0 => Some(Duration::from_secs(seconds)),
        _ => {
            log::warn!("{CAPTURE_LIMIT}={seconds} is not a number of seconds; ignored");
            None
        }
    }
}

fn sharing_at_start(latch: &Path) -> Sharing {
    if !latch.exists() {
        return Sharing::default();
    }
    log::warn!(
        "pointer sharing stays off: a capture was cut short ({}); SetPointerSharing(KEY, true) turns it on for that device",
        latch.display()
    );
    Sharing::none()
}

pub(crate) fn start(state_dir: &Path) -> Option<Running> {
    if env::var(CAPTURE_SWITCH).is_ok_and(|switch| switch == SWITCHED_OFF) {
        log::info!("pointer sharing is off ({CAPTURE_SWITCH}={SWITCHED_OFF})");
        return None;
    }
    let latch = state_dir.join(LATCH_FILE);
    let sharing = sharing_at_start(&latch);
    let limit = capture_limit();
    if let Some(limit) = limit {
        log::info!("each crossing ends after {} s", limit.as_secs());
    }
    let (commands, on_command) = unbounded_channel();
    let (inputs, on_input) = mpsc::channel();
    let (holder_changed, holder) = watch::channel(None);
    let ports = HidPorts::default();
    let stalled = latch.clone();
    let stall = StallGuard::start(LOOP_STALL_LIMIT, move || {
        stop_everything(&stalled, "the pointer loop stalled");
    });
    let capped = latch.clone();
    let cap = limit.map(|limit| {
        StallGuard::start(limit + CAP_GRACE, move || {
            stop_everything(&capped, "a crossing outlived its limit");
        })
    });
    let capture = PortalCapture {
        commands,
        latch: latch.clone(),
    };
    let mut pilot = Pilot::new(HidSinks::new(ports.clone()), capture, Some(stall));
    pilot.set_visit_limit(limit);
    let driver = Driver::new(pilot, sharing.clone(), cap, Instant::now());
    let backlog = Backlog::default();
    let reading = backlog.clone();
    let driving = thread::Builder::new()
        .name("mars-link-pointer".into())
        .spawn(move || {
            driver::drive(driver, &on_input, &backlog, |device| {
                holder_changed.send_replace(device.map(str::to_owned));
            });
        });
    if let Err(error) = driving {
        log::error!("no pointer sharing: {error}");
        return None;
    }
    let portal = tokio::spawn(portal::run(on_command, inputs.clone(), reading));
    let universal = Universal {
        inputs,
        ports,
        holder,
        sharing: Arc::new(Mutex::new(sharing)),
        latch,
        cable: Arc::default(),
    };
    Some(Running { universal, portal })
}

pub(crate) async fn stop(running: Option<Running>) {
    let Some(running) = running else {
        return;
    };
    running.universal.inputs.send(Input::Stop).ok();
    if time::timeout(STOP_LIMIT, running.portal).await.is_err() {
        log::warn!("the capture session did not close in time");
    }
}

pub(crate) fn signal_moves(universal: Option<&Universal>, bus: &Connection) {
    if let Some(universal) = universal {
        tokio::spawn(universal.clone().follow_moves(bus.clone()));
        tokio::spawn(universal.clone().follow_cable_routes(bus.clone()));
    }
}

impl Universal {
    pub(crate) fn event(&self, event: Event) {
        self.inputs.send(Input::Pointer(event)).ok();
    }

    pub(crate) fn holder(&self) -> Option<String> {
        self.holder.borrow().clone()
    }

    pub(crate) fn sharing(&self) -> Sharing {
        lock(&self.sharing).clone()
    }

    pub(crate) fn set_sharing(&self, device: &str, on: bool) {
        if on
            && self.latch.exists()
            && let Err(error) = fs::remove_file(&self.latch)
        {
            log::warn!("{}: {error}", self.latch.display());
        }
        self.change_sharing(|sharing| sharing.set(device, on));
    }

    pub(crate) fn forget(&self, device: &str) {
        self.change_sharing(|sharing| sharing.forget(device));
    }

    fn change_sharing(&self, change: impl FnOnce(&mut Sharing)) {
        let mut sharing = lock(&self.sharing);
        change(&mut sharing);
        self.inputs.send(Input::Sharing(sharing.clone())).ok();
    }

    pub(crate) fn cable_linked(&self, device: &str, usb: nusb::Device) {
        let universal = self.clone();
        let key = device.to_owned();
        let mut cable = lock(&self.cable.hids);
        cable.started += 1;
        let attempt = cable.started;
        let registering = tokio::spawn(async move {
            cable_hid::register_until(&usb, &key, cable_hid::RETRY_EVERY).await;
            {
                let mut cable = lock(&universal.cable.hids);
                if cable.registering.get(&key).map(|(at, _)| *at) != Some(attempt) {
                    return;
                }
                cable.registering.remove(&key);
                cable.registered.insert(key.clone());
            }
            log::info!("{key} has the laptop's pointer over the cable");
            universal.cable.changed.send_replace(());
            universal.ports.add(&key, Arc::new(usb) as Arc<dyn HidPort>);
            universal.event(Event::Listening {
                device: key,
                listening: true,
            });
        });
        if let Some((_, earlier)) = cable
            .registering
            .insert(device.to_owned(), (attempt, registering))
        {
            earlier.abort();
        }
    }

    pub(crate) fn takes_pointer_by_cable(&self, device: &str) -> bool {
        lock(&self.cable.hids).registered.contains(device)
    }

    pub(crate) fn offer_port(&self, device: &str, port: Arc<dyn HidPort>) {
        if self.ports.add_unless_present(device, port) {
            log::info!("{device} has the laptop's pointer over Bluetooth");
            self.event(Event::Listening {
                device: device.to_owned(),
                listening: true,
            });
        }
    }

    pub(crate) fn withdraw_port(&self, device: &str, port: &Arc<dyn HidPort>) {
        if self.ports.remove_if_same(device, port) {
            self.event(Event::Listening {
                device: device.to_owned(),
                listening: false,
            });
        }
    }

    pub(crate) async fn cable_unlinked(&self, device: &str, usb: &nusb::Device) {
        let had_pointer = {
            let mut cable = lock(&self.cable.hids);
            if let Some((_, registering)) = cable.registering.remove(device) {
                registering.abort();
            }
            cable.registered.remove(device)
        };
        if !had_pointer {
            return;
        }
        self.cable.changed.send_replace(());
        self.event(Event::LinkLost {
            device: device.to_owned(),
        });
        self.event(Event::Listening {
            device: device.to_owned(),
            listening: false,
        });
        self.ports.remove(device);
        for hid in [AccessoryHid::Keyboard, AccessoryHid::Mouse] {
            accessory_hid::unregister(usb, hid).await.ok();
        }
    }

    async fn follow_cable_routes(self, bus: Connection) {
        let emitter = SignalEmitter::new(&bus, OBJECT_PATH).expect("the object path is valid");
        let mut changed = self.cable.changed.subscribe();
        while changed.changed().await.is_ok() {
            if let Err(error) = LinkService::pointers_changed(&emitter).await {
                log::debug!("a D-Bus signal was not sent: {error}");
            }
        }
    }

    async fn follow_moves(self, bus: Connection) {
        let emitter = SignalEmitter::new(&bus, OBJECT_PATH).expect("the object path is valid");
        let mut holder = self.holder;
        while holder.changed().await.is_ok() {
            let device = holder.borrow_and_update().clone().unwrap_or_default();
            if let Err(error) = LinkService::pointer_moved(&emitter, &device).await {
                log::debug!("a D-Bus signal was not sent: {error}");
            }
        }
    }
}
