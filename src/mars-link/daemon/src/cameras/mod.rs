mod device;
mod monitor;

use std::collections::HashMap;
use std::collections::HashSet;
use std::env;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use std::time::Instant;

use mars_link_camera::feed;
use mars_link_camera::feed::FromMonitor;
use mars_link_camera::feed::ToMonitor;
use mars_link_camera::packets;
use mars_link_camera::record;
use mars_link_camera::record::CameraFrame;
use mars_link_core::DeviceView;
use mars_link_core::NodeHandle;
use mars_link_core::lock;
use mars_link_proto::PublicKey;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;
use serde_json::json;
use tokio::sync::mpsc;
use tokio::sync::oneshot;
use zbus::Connection;
use zbus::object_server::SignalEmitter;

use self::device::CameraDevice;
pub(crate) use self::device::CameraRow;
use self::device::Feed;
use self::monitor::MonitorLink;
use crate::Radios;
use crate::bus::LinkService;
use crate::bus::OBJECT_PATH;
use crate::devices::Devices;
use crate::packet::Packet;
use crate::state_files;

pub(crate) type SourceRow = (String, String);

const FEED_FOR_TESTS: &str = "MARS_LINK_CAMERA_FEED";
const RUNTIME_DIR: &str = "XDG_RUNTIME_DIR";
const CHOICES_FILE: &str = "camera.json";
const FIRST_RETRY: Duration = Duration::from_secs(1);
const LAST_RETRY: Duration = Duration::from_secs(30);
const KNOWN_LENSES: [&str; 2] = ["back", "front"];
const OFF_IN_THIS_MODE: &str = "the camera is off in this mode";
const NOT_RUNNING: &str = "mars-camera isn't running";
const STOPPING: &str = "mars-link is stopping";

enum Event {
    DevicesChanged,
    DeviceState {
        device: PublicKey,
        body: Value,
    },
    Record {
        device: PublicKey,
        message: Vec<u8>,
    },
    Monitor {
        generation: u64,
        heard: Option<FromMonitor>,
    },
    SetSource {
        key: String,
        lens: String,
        reply: oneshot::Sender<Result<(), String>>,
    },
    Forget {
        device: PublicKey,
    },
}

#[derive(Default)]
struct Shown {
    rows: Vec<CameraRow>,
    source: SourceRow,
}

#[derive(Default, Serialize, Deserialize)]
struct Choices {
    lenses: HashMap<String, String>,
}

#[derive(Clone)]
pub(crate) struct Cameras {
    events: mpsc::UnboundedSender<Event>,
    shown: Arc<Mutex<Shown>>,
}

impl Cameras {
    pub(crate) fn start(
        node: NodeHandle,
        radios: Radios,
        state_dir: &Path,
        devices: &Devices,
    ) -> (Self, Pending) {
        let (events, heard) = mpsc::unbounded_channel();
        let shown = Arc::new(Mutex::new(Shown::default()));
        let choices_file = state_dir.join(CHOICES_FILE);
        let choices = state_files::read_json::<Choices>(&choices_file)
            .inspect_err(|error| log::warn!("the camera choices weren't read: {error}"))
            .ok()
            .flatten()
            .unwrap_or_default();
        let cameras = Self {
            events: events.clone(),
            shown: Arc::clone(&shown),
        };
        let actor = Actor {
            node,
            feed: feed_path(radios),
            events,
            devices: HashMap::new(),
            names: HashMap::new(),
            wanted: HashSet::new(),
            choices,
            choices_file,
            monitor: None,
            generation: 0,
            retry_at: None,
            backoff: FIRST_RETRY,
            source: String::new(),
            showing: String::new(),
            shown,
            bus: None,
        };
        let forgetting = cameras.clone();
        devices.on_forget(move |device| {
            if let Ok(key) = device.parse() {
                forgetting.forget(key);
            }
        });
        (cameras, Pending { actor, heard })
    }

    fn tell(&self, event: Event) {
        self.events.send(event).ok();
    }

    pub(crate) fn rows(&self) -> Vec<CameraRow> {
        lock(&self.shown).rows.clone()
    }

    pub(crate) fn source(&self) -> SourceRow {
        lock(&self.shown).source.clone()
    }

    pub(crate) async fn set_source(&self, key: String, lens: String) -> Result<(), String> {
        let (reply, answer) = oneshot::channel();
        self.tell(Event::SetSource { key, lens, reply });
        answer.await.unwrap_or_else(|_| Err(STOPPING.to_owned()))
    }

    pub(crate) fn devices_changed(&self) {
        self.tell(Event::DevicesChanged);
    }

    pub(crate) fn on_packet(&self, peer: PublicKey, kind: &str, body: &Value) -> bool {
        if kind != packets::STATE {
            return false;
        }
        self.tell(Event::DeviceState {
            device: peer,
            body: body.clone(),
        });
        true
    }

    pub(crate) fn on_record(&self, peer: PublicKey, message: &[u8]) -> bool {
        if !record::is_camera(message) {
            return false;
        }
        self.tell(Event::Record {
            device: peer,
            message: message.to_vec(),
        });
        true
    }

    pub(crate) fn forget(&self, device: PublicKey) {
        self.tell(Event::Forget { device });
    }
}

fn feed_path(radios: Radios) -> Option<PathBuf> {
    if !radios.on() {
        return env::var_os(FEED_FOR_TESTS).map(PathBuf::from);
    }
    let Some(runtime) = env::var_os(RUNTIME_DIR) else {
        log::warn!("no camera feed: {RUNTIME_DIR} is not set");
        return None;
    };
    Some(
        PathBuf::from(runtime)
            .join(feed::SOCKET_DIR)
            .join(feed::SOCKET_NAME),
    )
}

pub(crate) struct Pending {
    actor: Actor,
    heard: mpsc::UnboundedReceiver<Event>,
}

impl Pending {
    pub(crate) fn run(mut self, bus: Connection) -> tokio::task::JoinHandle<()> {
        self.actor.bus = Some(bus);
        tokio::spawn(self.actor.run(self.heard))
    }
}

struct Actor {
    node: NodeHandle,
    feed: Option<PathBuf>,
    events: mpsc::UnboundedSender<Event>,
    devices: HashMap<String, CameraDevice>,
    names: HashMap<String, String>,
    wanted: HashSet<String>,
    choices: Choices,
    choices_file: PathBuf,
    monitor: Option<MonitorLink>,
    generation: u64,
    retry_at: Option<Instant>,
    backoff: Duration,
    source: String,
    showing: String,
    shown: Arc<Mutex<Shown>>,
    bus: Option<Connection>,
}

impl Actor {
    async fn run(mut self, mut heard: mpsc::UnboundedReceiver<Event>) {
        if self.feed.is_some() {
            self.connect().await;
        }
        self.follow().await;
        self.publish().await;
        loop {
            let retry_at = self.retry_at;
            let woke = tokio::select! {
                event = heard.recv() => Woke::from(event),
                () = sleep_until(retry_at) => Woke::Timer,
            };
            let changed = match woke {
                Woke::Closed => return,
                Woke::Event(event) => self.handle(event).await,
                Woke::Timer => {
                    self.retry_at = None;
                    self.follow().await;
                    true
                }
            };
            if changed {
                self.publish().await;
            }
        }
    }

    async fn handle(&mut self, event: Event) -> bool {
        match event {
            Event::DevicesChanged => {
                self.follow_devices().await;
                self.follow().await;
                true
            }
            Event::DeviceState { device, body } => {
                let key = device.to_string();
                if !self.devices.contains_key(&key) {
                    self.follow_devices().await;
                    let name = self.names.get(&key).cloned().unwrap_or_default();
                    self.devices
                        .insert(key.clone(), CameraDevice::new(device, name));
                }
                if let Some(camera) = self.devices.get_mut(&key) {
                    camera.told(&body);
                }
                self.follow().await;
                true
            }
            Event::Record { device, message } => {
                self.record(&device.to_string(), &message).await;
                false
            }
            Event::Monitor { generation, heard } => {
                if generation != self.generation || self.monitor.is_none() {
                    return false;
                }
                self.heard(heard).await;
                true
            }
            Event::SetSource { key, lens, reply } => {
                let answer = self.set_source(key, lens).await;
                reply.send(answer).ok();
                true
            }
            Event::Forget { device } => {
                let key = device.to_string();
                self.unlinked(&key);
                self.wanted.remove(&key);
                if self.choices.lenses.remove(&key).is_some() {
                    self.save_choices();
                }
                true
            }
        }
    }

    async fn heard(&mut self, heard: Option<FromMonitor>) {
        match heard {
            None => {
                log::info!("the camera feed closed");
                self.monitor = None;
                self.wanted.clear();
                self.showing.clear();
                for camera in self.devices.values_mut() {
                    camera.offered = None;
                }
                self.follow().await;
            }
            Some(FromMonitor::Want { on, key }) => {
                if on {
                    self.wanted.insert(key);
                } else {
                    self.wanted.remove(&key);
                }
                self.follow().await;
            }
            Some(FromMonitor::Keyframe { key }) => {
                if let Some(camera) = self.devices.get(&key)
                    && camera.started.is_some()
                {
                    let peer = camera.peer;
                    self.send(peer, packets::KEYFRAME, json!({})).await;
                }
            }
            Some(FromMonitor::State { source, showing }) => {
                self.source = source;
                self.showing = showing;
            }
        }
    }

    async fn follow_devices(&mut self) {
        let Ok(views) = self.node.devices().await else {
            return;
        };
        self.names = views
            .into_iter()
            .filter(DeviceView::is_linked)
            .map(|view| (view.key, view.name))
            .collect();
        let gone: Vec<String> = self
            .devices
            .keys()
            .filter(|key| !self.names.contains_key(*key))
            .cloned()
            .collect();
        for key in gone {
            self.unlinked(&key);
        }
        for (key, camera) in &mut self.devices {
            if let Some(name) = self.names.get(key) {
                camera.name.clone_from(name);
            }
        }
    }

    fn unlinked(&mut self, key: &str) {
        let Some(camera) = self.devices.remove(key) else {
            return;
        };
        if camera.offered.is_some()
            && let Some(monitor) = &self.monitor
        {
            let key = key.to_owned();
            monitor.tell(&ToMonitor::Gone { key });
        }
    }

    async fn follow(&mut self) {
        self.connect_if_wanted().await;
        let Some(monitor) = &self.monitor else {
            self.stop_all().await;
            return;
        };
        let mut packets = Vec::new();
        for (key, camera) in &mut self.devices {
            let offer = camera
                .offerable()
                .then(|| (camera.name.clone(), camera.lenses.clone()));
            if offer != camera.offered {
                let key = key.clone();
                match &offer {
                    Some((name, lenses)) => monitor.tell(&ToMonitor::Offer {
                        key,
                        name: name.clone(),
                        lenses: lenses.clone(),
                    }),
                    None => monitor.tell(&ToMonitor::Gone { key }),
                }
                camera.offered = offer;
            }
            let lens = (camera.offerable() && self.wanted.contains(key))
                .then(|| camera.lens_for(self.choices.lenses.get(key)));
            if lens != camera.started {
                packets.push((camera.peer, start_or_stop(lens.as_deref())));
                camera.start(lens);
            }
        }
        for (peer, (kind, body)) in packets {
            self.send(peer, kind, body).await;
        }
    }

    async fn stop_all(&mut self) {
        let mut stopped = Vec::new();
        for camera in self.devices.values_mut() {
            if camera.started.is_some() {
                camera.start(None);
                stopped.push(camera.peer);
            }
        }
        for peer in stopped {
            self.send(peer, packets::STOP, json!({})).await;
        }
    }

    async fn connect_if_wanted(&mut self) {
        let wanted = self.feed.is_some()
            && self.monitor.is_none()
            && self.devices.values().any(CameraDevice::offerable);
        if !wanted {
            self.retry_at = None;
            self.backoff = FIRST_RETRY;
            return;
        }
        if self.retry_at.is_none() {
            self.connect().await;
        }
    }

    async fn connect(&mut self) -> bool {
        let Some(path) = &self.feed else {
            return false;
        };
        self.generation += 1;
        match MonitorLink::connect(path, self.generation, &self.events).await {
            Ok(monitor) => {
                log::info!("the camera feed is open");
                self.monitor = Some(monitor);
                self.retry_at = None;
                self.backoff = FIRST_RETRY;
                true
            }
            Err(error) => {
                log::debug!("the camera feed didn't open: {error}");
                self.retry_at = Some(Instant::now() + self.backoff);
                self.backoff = (self.backoff * 2).min(LAST_RETRY);
                false
            }
        }
    }

    async fn set_source(&mut self, key: String, lens: String) -> Result<(), String> {
        if self.feed.is_none() {
            return Err(OFF_IN_THIS_MODE.to_owned());
        }
        if !lens.is_empty() && !KNOWN_LENSES.contains(&lens.as_str()) {
            return Err(format!("there is no {lens} camera"));
        }
        if let Some(camera) = self.devices.get(&key)
            && !lens.is_empty()
            && !camera.lenses.contains(&lens)
        {
            return Err(format!("{} has no {lens} camera", camera.name));
        }
        if self.monitor.is_none() && !self.connect().await {
            return Err(NOT_RUNNING.to_owned());
        }
        if let Some(monitor) = &self.monitor {
            monitor.tell(&ToMonitor::Use { key: key.clone() });
        }
        if !key.is_empty() && !lens.is_empty() {
            let before = self.choices.lenses.insert(key.clone(), lens);
            if before != self.choices.lenses.get(&key).cloned() {
                self.save_choices();
            }
        }
        self.source = key;
        self.follow().await;
        Ok(())
    }

    fn save_choices(&self) {
        if let Err(error) = state_files::write_private_json(&self.choices_file, &self.choices) {
            log::warn!("the camera choices weren't saved: {error}");
        }
    }

    async fn record(&mut self, key: &str, message: &[u8]) {
        let Some((frame, access_unit)) = CameraFrame::read(message) else {
            return;
        };
        let Some(camera) = self.devices.get_mut(key) else {
            return;
        };
        if camera.started.is_none() {
            return;
        }
        let peer = camera.peer;
        let ack = camera.frame_arrived();
        let mut ask_keyframe = false;
        if let Some(monitor) = &self.monitor
            && (frame.keyframe || !camera.waits_for_keyframe)
        {
            let message = feed::frame_message(
                frame.keyframe,
                frame.rotation,
                frame.captured_us,
                access_unit,
            );
            camera.waits_for_keyframe = !monitor.frame(message);
            ask_keyframe = camera.waits_for_keyframe;
        }
        if ack {
            self.send(peer, packets::ACK, json!({ "frame": frame.frame }))
                .await;
        }
        if ask_keyframe {
            self.send(peer, packets::KEYFRAME, json!({})).await;
        }
    }

    async fn send(&self, peer: PublicKey, kind: &str, body: Value) {
        let packet = Packet::new(kind, body);
        if self.node.send(peer, packet.to_bytes()).await.is_err() {
            log::debug!("{kind} was not sent: {STOPPING}");
        }
    }

    fn feed_state(&self) -> Feed {
        match (&self.feed, &self.monitor) {
            (None, _) => Feed::OffInThisMode,
            (Some(_), None) => Feed::NotRunning,
            (Some(_), Some(_)) => Feed::Running,
        }
    }

    fn source_row(&self) -> SourceRow {
        let lens = self
            .devices
            .get(&self.source)
            .map(|camera| camera.lens_for(self.choices.lenses.get(&self.source)))
            .or_else(|| self.choices.lenses.get(&self.source).cloned())
            .unwrap_or_default();
        (self.source.clone(), lens)
    }

    async fn publish(&mut self) {
        let feed = self.feed_state();
        let mut rows: Vec<CameraRow> = self
            .devices
            .iter()
            .filter(|(_, camera)| camera.offerable())
            .map(|(key, camera)| camera.row(key, feed, &self.showing))
            .collect();
        rows.sort();
        let source = self.source_row();
        {
            let mut shown = lock(&self.shown);
            if shown.rows == rows && shown.source == source {
                return;
            }
            shown.rows = rows;
            shown.source = source;
        }
        let Some(bus) = &self.bus else {
            return;
        };
        let emitter = SignalEmitter::new(bus, OBJECT_PATH).expect("the object path is valid");
        if let Err(error) = LinkService::cameras_changed(&emitter).await {
            log::debug!("a D-Bus signal was not sent: {error}");
        }
    }
}

enum Woke {
    Event(Event),
    Timer,
    Closed,
}

impl From<Option<Event>> for Woke {
    fn from(event: Option<Event>) -> Self {
        event.map_or(Woke::Closed, Woke::Event)
    }
}

fn start_or_stop(lens: Option<&str>) -> (&'static str, Value) {
    match lens {
        Some(lens) => (
            packets::START,
            json!({
                "lens": lens,
                "width": packets::WIDTH,
                "height": packets::HEIGHT,
                "fps": packets::FPS,
            }),
        ),
        None => (packets::STOP, json!({})),
    }
}

async fn sleep_until(wake: Option<Instant>) {
    match wake {
        Some(at) => tokio::time::sleep_until(at.into()).await,
        None => std::future::pending().await,
    }
}
