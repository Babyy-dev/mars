use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::mpsc as std_mpsc;
use std::thread;

use mars_link_core::Node;
use mars_link_core::NodeConfig;
use mars_link_core::NodeHandle;
use mars_link_core::Notice;
use mars_link_core::Notices;
use mars_link_display::record;
use mars_link_files::TransferEvent;
use mars_link_files::Transfers;
use mars_link_proto::PublicKey;
use tokio::runtime;
use tokio::sync::mpsc;

use crate::audio;
use crate::audio::Lanes;
use crate::requests;

const FRAME_QUEUE: usize = 16;

pub(crate) static RUNNING: OnceLock<Running> = OnceLock::new();

pub(crate) struct Running {
    node: NodeHandle,
    files: Transfers,
    runtime: runtime::Handle,
    notices: Mutex<mpsc::UnboundedReceiver<String>>,
    frames: Mutex<mpsc::Receiver<Vec<u8>>>,
    sound: Mutex<mpsc::Receiver<Vec<u8>>>,
    lanes: Arc<Lanes>,
}

struct Started {
    node: NodeHandle,
    files: Transfers,
    runtime: runtime::Handle,
    notices: mpsc::UnboundedReceiver<String>,
    frames: mpsc::Receiver<Vec<u8>>,
    sound: mpsc::Receiver<Vec<u8>>,
    lanes: Arc<Lanes>,
}

impl Running {
    pub(crate) fn start(state_dir: PathBuf, name: String) -> Result<(), String> {
        if RUNNING.get().is_some() {
            return Err("mars-link is already running".to_owned());
        }
        start_logging();
        let (ready, started) = std_mpsc::channel();
        thread::Builder::new()
            .name("mars-link".to_owned())
            .spawn(move || run(state_dir, name, &ready))
            .map_err(|error| error.to_string())?;
        let Started {
            node,
            files,
            runtime,
            notices,
            frames,
            sound,
            lanes,
        } = started
            .recv()
            .map_err(|_| "mars-link stopped while starting".to_owned())??;
        RUNNING
            .set(Self {
                node,
                files,
                runtime,
                notices: Mutex::new(notices),
                frames: Mutex::new(frames),
                sound: Mutex::new(sound),
                lanes,
            })
            .map_err(|_| "mars-link is already running".to_owned())
    }

    pub(crate) fn next_notice(&self) -> Option<String> {
        self.notices.lock().ok()?.blocking_recv()
    }

    pub(crate) fn next_frame(&self) -> Option<Vec<u8>> {
        self.frames.lock().ok()?.blocking_recv()
    }

    pub(crate) fn next_audio(&self) -> Option<Vec<u8>> {
        self.sound.lock().ok()?.blocking_recv()
    }

    pub(crate) fn send_record(&self, device: &str, record: Vec<u8>) -> bool {
        let Ok(peer) = device.parse::<PublicKey>() else {
            return false;
        };
        let lane = self
            .lanes
            .cached(peer)
            .or_else(|| self.runtime.block_on(self.lanes.get(&self.node, peer)));
        lane.is_some_and(|lane| lane.try_send(record).is_ok())
    }

    pub(crate) fn call(&self, request: &str) -> String {
        self.runtime
            .block_on(requests::answer(&self.node, &self.files, request))
            .to_string()
    }
}

fn run(state_dir: PathBuf, name: String, ready: &std_mpsc::Sender<Result<Started, String>>) {
    let runtime = match runtime::Builder::new_current_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(error) => {
            ready.send(Err(error.to_string())).ok();
            return;
        }
    };
    let started = {
        let _entered = runtime.enter();
        Node::start(NodeConfig {
            state_dir,
            name,
            direct_group: None,
        })
    };
    match started {
        Ok((node, handle, notices)) => {
            let handle_for_audio = handle.clone();
            let (files, file_events) = Transfers::new(handle.clone());
            let (notices_told, heard) = mpsc::unbounded_channel();
            let (frames_told, frames) = mpsc::channel(FRAME_QUEUE);
            let (sound_told, sound) = mpsc::channel(audio::SPEAKER_QUEUE);
            let lanes = Arc::new(Lanes::default());
            let started = Started {
                node: handle,
                files: files.clone(),
                runtime: runtime.handle().clone(),
                notices: heard,
                frames,
                sound,
                lanes: Arc::clone(&lanes),
            };
            let told = Told {
                notices: notices_told,
                frames: frames_told,
                sound: sound_told,
                lanes,
            };
            ready.send(Ok(started)).ok();
            runtime.spawn(pass_on(notices, file_events, files, handle_for_audio, told));
            runtime.block_on(node.run());
        }
        Err(error) => {
            ready.send(Err(error.to_string())).ok();
        }
    }
}

struct Told {
    notices: mpsc::UnboundedSender<String>,
    frames: mpsc::Sender<Vec<u8>>,
    sound: mpsc::Sender<Vec<u8>>,
    lanes: Arc<Lanes>,
}

async fn pass_on(
    mut notices: Notices,
    mut file_events: mpsc::UnboundedReceiver<TransferEvent>,
    files: Transfers,
    node: NodeHandle,
    told: Told,
) {
    loop {
        let json = tokio::select! {
            notice = notices.recv() => match notice {
                Some(Notice::Message { message, .. }) if record::is_frame(&message) => {
                    if told.frames.try_send(message).is_err() {
                        log::debug!("a display frame was dropped: nothing reads them");
                    }
                    continue;
                }
                Some(Notice::Message { peer, message }) if mars_link_audio::record::is_audio(&message) => {
                    audio::route(&node, &told.lanes, &told.sound, peer, message).await;
                    continue;
                }
                Some(Notice::Message { peer, message }) if files.on_message(peer, &message) => {
                    continue;
                }
                Some(notice) => requests::notice_json(notice),
                None => return,
            },
            Some(event) = file_events.recv() => requests::transfer_json(event),
        };
        if told.notices.send(json.to_string()).is_err() {
            return;
        }
    }
}

#[cfg(target_os = "android")]
fn start_logging() {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Debug)
            .with_tag("mars-link"),
    );
}

#[cfg(not(target_os = "android"))]
fn start_logging() {}
