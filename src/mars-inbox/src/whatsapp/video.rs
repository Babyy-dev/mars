//! Video in a call. Ours: the camera, when it's on, through GStreamer (a subprocess) into
//! H.264 the call carries as it is. Theirs: the access units as they come. Both go to the
//! shell as they travel, through two pipes it plays (in $XDG_RUNTIME_DIR/mars-inbox): it
//! decodes and draws them; nothing is decoded here.
//!
//! The camera is PipeWire's (its libcamera node: the laptop's own camera, not the relay),
//! or whatever GStreamer source MARS_INBOX_CAMERA names (`videotestsrc is-live=true` to
//! try it without one). A shared screen takes the camera's place (a call between two
//! people has no second picture: sharing is sending the screen as our video), larger and
//! sharper, for text to be read on a phone.

use std::fs::File;
use std::io::{ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use log::{info, warn};
use tokio::io::AsyncReadExt;
use tokio::process::{Child, Command};

use crate::screen::Screen;
use whatsapp_rust::voip::{VideoFrame, VideoSink, VideoSource};
use whatsapp_rust::wacore::voip::h264::{AnnexBAuSplitter, au_has_idr};

pub const FPS: u32 = 15;
const WIDTH: u32 = 960;
const HEIGHT: u32 = 540;
const BITRATE: u32 = 900_000;
/// A shared screen's picture (16:10 and such fit inside it, with bars).
const SCREEN_WIDTH: u32 = 1280;
const SCREEN_HEIGHT: u32 = 720;
const SCREEN_BITRATE: u32 = 1_500_000;
const O_NONBLOCK: i32 = 0o4000;
/// A camera that gives no picture for this long is said to be silent.
const SILENT_AFTER: Duration = Duration::from_secs(5);

/// In a group call, the pictures of this many people at most are shown (each a pipe).
pub const GROUP_PICTURES: usize = 4;

/// Where the shell finds one person's picture in a group call.
fn group_pipe_path(n: usize) -> PathBuf {
    pipe_paths().0.with_file_name(format!("call-theirs-{n}.h264"))
}

/// Where the shell finds a call's video: (theirs, ours).
pub fn pipe_paths() -> (PathBuf, PathBuf) {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("mars-inbox");
    (dir.join("call-theirs.h264"), dir.join("call-ours.h264"))
}

/// A pipe the shell reads one video from: access units written as they come, from a thread
/// of its own (a slow reader drops frames, never holds the call up). One that opens late,
/// or after a frame was dropped, is given the last keyframe first, then waits for the next
/// keyframe before any other frame, so its decoder never starts mid-picture.
struct Pipe {
    frames: SyncSender<(Vec<u8>, bool)>,
    /// A frame was dropped on the way to the writer: it waits for the next keyframe.
    gap: Arc<AtomicBool>,
}

impl Pipe {
    fn open(path: PathBuf, on_reader: Option<Box<dyn Fn() + Send>>) -> Pipe {
        let (frames, rx) = sync_channel::<(Vec<u8>, bool)>(6);
        let gap = Arc::new(AtomicBool::new(false));
        let writer_gap = gap.clone();
        std::thread::spawn(move || write_pipe(&path, rx, on_reader, &writer_gap));
        Pipe { frames, gap }
    }

    fn send(&self, au: &[u8], key: bool) {
        if let Err(TrySendError::Full(_)) = self.frames.try_send((au.to_vec(), key)) {
            self.gap.store(true, Ordering::Relaxed);
        }
    }
}

fn write_pipe(path: &Path, rx: Receiver<(Vec<u8>, bool)>, on_reader: Option<Box<dyn Fn() + Send>>, gap: &AtomicBool) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if !path.exists() {
        let _ = std::process::Command::new("mkfifo").arg(path).status();
    }
    let mut out: Option<File> = None;
    let mut need_key = true;
    while let Ok((au, key)) = rx.recv() {
        if gap.swap(false, Ordering::Relaxed) {
            need_key = true; // a frame was dropped on the way here
        }
        if out.is_none() {
            // a reader there? (no reader: ENXIO, and the frame goes nowhere)
            match std::fs::OpenOptions::new().write(true).custom_flags(O_NONBLOCK).open(path) {
                Ok(file) => {
                    out = Some(file);
                    need_key = true;
                    // (it starts at the next keyframe, asked for now: the frames after the
                    // last one we have need the ones in between, which it never had)
                    if let Some(callback) = &on_reader {
                        callback();
                    }
                }
                Err(_) => continue,
            }
        }
        if need_key && !key {
            continue;
        }
        need_key = false;
        if write_all(out.as_mut().unwrap(), &au).is_err() {
            out = None; // the reader went (or fell too far behind)
        }
    }
    let _ = std::fs::remove_file(path);
}

/// The whole of `data`, into a pipe that may be full a moment: retried for up to 150 ms.
fn write_all(out: &mut File, mut data: &[u8]) -> std::io::Result<()> {
    let until = Instant::now() + Duration::from_millis(150);
    while !data.is_empty() {
        match out.write(data) {
            Ok(n) => data = &data[n..],
            Err(e) if e.kind() == ErrorKind::WouldBlock && Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(3))
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// A call's video, both ways.
pub struct Video {
    /// What's wrong with your camera, for the call to say: "" nothing, "off" (switched off
    /// with the camera key), "silent" (on, and no picture has come).
    on_note: Arc<dyn Fn(&'static str) + Send + Sync>,
    to_call: (async_channel::Sender<Vec<u8>>, async_channel::Receiver<Vec<u8>>),
    from_call: async_channel::Sender<VideoFrame>,
    ours: Mutex<Option<Pipe>>,
    sending: Mutex<Option<Sending>>,
    /// Which pipeline is the newest (an older one's end says nothing about this one).
    generation: AtomicU32,
}

/// Our picture as it's being made: the pipeline, and the screen it shows (None: the camera).
struct Sending {
    _pipeline: Child,
    screen: Option<Screen>,
}

impl Video {
    /// on_theirs_opened: the shell began to show their video (ask them for a keyframe);
    /// on_turned(quarter turns): their picture is to be shown turned (their phone turned);
    /// on_note: what's wrong with your camera changed (see `Video::on_note`); "share-ended":
    /// the shared screen's stream ended (its window closed, the portal stopped it).
    /// on_group(pictures): in a group call, whose pictures are where now, as (their id, the
    /// pipe, quarter turns), in the order they first came (GROUP_PICTURES at most).
    pub fn new(
        on_theirs_opened: Box<dyn Fn() + Send>,
        on_turned: Box<dyn Fn(u8) + Send>,
        on_note: Arc<dyn Fn(&'static str) + Send + Sync>,
        on_group: Box<dyn Fn(Vec<(String, String, u8)>) + Send>,
    ) -> Arc<Video> {
        let (theirs_path, ours_path) = pipe_paths();
        let theirs = Pipe::open(theirs_path, Some(on_theirs_opened));
        let (from_call, incoming) = async_channel::bounded::<VideoFrame>(8);
        tokio::spawn(async move {
            let mut turned = 0u8;
            // a group call's: one pipe each (one decoder can't take two people's pictures)
            let mut people: Vec<(String, Pipe, u8, String)> = Vec::new();
            while let Ok(frame) = incoming.recv().await {
                if let Some(sender) = frame.sender.as_ref() {
                    let who = sender.to_non_ad_string();
                    let at = match people.iter().position(|(id, ..)| *id == who) {
                        Some(at) => at,
                        None if people.len() < GROUP_PICTURES => {
                            let path = group_pipe_path(people.len());
                            let shown = path.to_string_lossy().into_owned();
                            people.push((who.clone(), Pipe::open(path, None), frame.orientation, shown));
                            info!("a picture in the group call: {who}");
                            on_group(people.iter().map(|(id, _, t, path)| (id.clone(), path.clone(), *t)).collect());
                            people.len() - 1
                        }
                        None => continue, // (more than are shown)
                    };
                    if people[at].2 != frame.orientation {
                        people[at].2 = frame.orientation;
                        on_group(people.iter().map(|(id, _, t, path)| (id.clone(), path.clone(), *t)).collect());
                    }
                    people[at].1.send(&frame.data, frame.keyframe);
                    continue;
                }
                if frame.orientation != turned {
                    turned = frame.orientation;
                    info!("their picture is turned: {turned}");
                    on_turned(turned);
                }
                theirs.send(&frame.data, frame.keyframe);
            }
        });
        Arc::new(Video {
            on_note,
            to_call: async_channel::bounded(4),
            from_call,
            ours: Mutex::new(Some(Pipe::open(ours_path, None))),
            sending: Mutex::new(None),
            generation: AtomicU32::new(0),
        })
    }

    /// The camera on (a shared screen it replaces). false: it can't be.
    pub fn camera_on(self: &Arc<Self>) -> bool {
        self.start(None)
    }

    /// The screen (or window) chosen in the portal, in the camera's place. false: it can't be.
    pub fn share(self: &Arc<Self>, screen: Screen) -> bool {
        self.start(Some(screen))
    }

    fn start(self: &Arc<Self>, screen: Option<Screen>) -> bool {
        let mut slot = self.sending.lock().unwrap();
        let sharing = screen.is_some();
        if !sharing && slot.as_ref().is_some_and(|now| now.screen.is_none()) {
            return true;
        }
        if !sharing && switched_off() {
            info!("the camera is switched off (the camera key)");
            (self.on_note)("off");
            return false;
        }
        let (source, width, height, bitrate, usage) = match &screen {
            Some(screen) => (
                format!("pipewiresrc path={} do-timestamp=true keepalive-time=500 always-copy=true", screen.node),
                SCREEN_WIDTH,
                SCREEN_HEIGHT,
                SCREEN_BITRATE,
                "screen",
            ),
            None => (camera_source(), WIDTH, HEIGHT, BITRATE, "camera"),
        };
        let what = if sharing { "the screen" } else { "the camera" };
        let pipeline = format!(
            "{source} ! videoconvert ! videoscale add-borders=true ! videorate ! \
             video/x-raw,format=I420,width={width},height={height},framerate={FPS}/1,pixel-aspect-ratio=1/1 ! \
             openh264enc bitrate={bitrate} gop-size={} complexity=low rate-control=bitrate usage-type={usage} ! \
             h264parse config-interval=-1 ! video/x-h264,stream-format=byte-stream,alignment=au ! fdsink fd=1 sync=false",
            FPS * 3
        );
        let child = Command::new("gst-launch-1.0")
            .arg("-q")
            .args(pipeline.split_whitespace())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn();
        let mut child = match child {
            Ok(child) => child,
            Err(e) => {
                warn!("{what}: {e}");
                return false;
            }
        };
        let Some(mut stdout) = child.stdout.take() else { return false };
        // what GStreamer says went wrong, into the log (its first few lines)
        if let Some(stderr) = child.stderr.take() {
            tokio::spawn(async move {
                use tokio::io::AsyncBufReadExt;
                let mut lines = tokio::io::BufReader::new(stderr).lines();
                let mut told = 0;
                while let Ok(Some(line)) = lines.next_line().await {
                    if told < 4 && !line.trim().is_empty() {
                        warn!("{what}: {line}");
                        told += 1;
                    }
                }
            });
        }
        let generation = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        *slot = Some(Sending { _pipeline: child, screen }); // (the one before stops: killed as it's dropped)
        info!("{what} on ({source})");
        let video: Weak<Video> = Arc::downgrade(self);
        let on_note = self.on_note.clone();
        on_note("");
        tokio::spawn(async move {
            let current = |video: &Weak<Video>| video.upgrade().is_some_and(|v| v.generation.load(Ordering::Relaxed) == generation);
            let mut splitter = AnnexBAuSplitter::default();
            let mut chunk = vec![0u8; 64 * 1024];
            let mut units = Vec::new();
            let mut pictured = false;
            loop {
                // the first picture: a camera that gives none in a while is said to be silent
                // (a driver that didn't start: the call goes on, saying so); a still screen
                // may give none, and is fine
                let read = stdout.read(&mut chunk);
                let n = if pictured || sharing {
                    read.await
                } else {
                    match tokio::time::timeout(SILENT_AFTER, read).await {
                        Ok(read) => read,
                        Err(_) => {
                            warn!("the camera gave no picture in {SILENT_AFTER:?}");
                            if current(&video) {
                                on_note("silent");
                            }
                            stdout.read(&mut chunk).await
                        }
                    }
                };
                let n = match n {
                    Ok(0) | Err(_) => {
                        if current(&video) {
                            if sharing {
                                info!("the shared screen's stream ended");
                                on_note("share-ended");
                            } else if !pictured {
                                on_note("silent"); // (it stopped before a single picture)
                            }
                        }
                        break;
                    }
                    Ok(n) => n,
                };
                if !pictured {
                    pictured = true;
                    if current(&video) {
                        on_note("");
                    }
                }
                splitter.push(&chunk[..n], &mut units);
                let Some(video) = video.upgrade() else { break };
                for au in units.drain(..) {
                    let key = au_has_idr(&au);
                    if let Some(ours) = video.ours.lock().unwrap().as_ref() {
                        ours.send(&au, key);
                    }
                    let _ = video.to_call.0.try_send(au); // (a full queue: this frame is dropped)
                }
            }
        });
        true
    }

    /// Our picture off: the camera's, or the shared screen's.
    pub fn camera_off(&self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
        if let Some(was) = self.sending.lock().unwrap().take() {
            info!("{} off", if was.screen.is_some() { "screen sharing" } else { "camera" });
        }
        (self.on_note)("");
    }

    /// The camera is on (not a shared screen).
    pub fn camera(&self) -> bool {
        self.sending.lock().unwrap().as_ref().is_some_and(|now| now.screen.is_none())
    }

    /// A screen is being shared.
    pub fn sharing(&self) -> bool {
        self.sending.lock().unwrap().as_ref().is_some_and(|now| now.screen.is_some())
    }

    /// The call is over: the camera off, and both pipes let go of (the library may hold on
    /// to its ends of this a while yet).
    pub fn close(&self) {
        self.camera_off();
        self.ours.lock().unwrap().take();
        self.from_call.close();
        self.to_call.0.close();
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        self.close();
    }
}

/// The camera key turned the camera off: on this laptop the camera's relay service stopped
/// (mars-toggle-camera). Where there is no such service, never.
fn switched_off() -> bool {
    let state = std::process::Command::new("systemctl")
        .args(["--user", "is-active", "camera-relay.service"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let Ok(state) = state else { return false };
    let state = String::from_utf8_lossy(&state.stdout);
    // (a unit that doesn't exist reads "inactive" too: is it there at all?)
    matches!(state.trim(), "inactive" | "failed" | "deactivating")
        && std::process::Command::new("systemctl")
            .args(["--user", "cat", "camera-relay.service"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
}

/// The GStreamer source the camera is read from.
fn camera_source() -> String {
    if let Ok(chosen) = std::env::var("MARS_INBOX_CAMERA")
        && !chosen.trim().is_empty()
    {
        return chosen;
    }
    // the libcamera node (the relay PipeWire also lists is a stand-in that may give nothing)
    let dump = std::process::Command::new("pw-dump").stdin(Stdio::null()).output().ok();
    let found = dump.and_then(|out| {
        let all: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
        all.as_array()?.iter().find_map(|o| {
            let props = o.get("info")?.get("props")?;
            (props.get("media.class")?.as_str()? == "Video/Source" && props.get("device.api")?.as_str()? == "libcamera")
                .then(|| props.get("node.name")?.as_str().map(str::to_string))
                .flatten()
        })
    });
    match found {
        Some(node) => format!("pipewiresrc target-object={node} do-timestamp=true"),
        None => "pipewiresrc do-timestamp=true".to_string(),
    }
}

/// What the call reads our video from.
#[derive(Clone)]
pub struct Source(pub Arc<Video>);

impl VideoSource for Source {
    fn frames(&self) -> async_channel::Receiver<Vec<u8>> {
        self.0.to_call.1.clone()
    }

    fn rtp_timestamp_stride(&self) -> u32 {
        90_000 / FPS
    }
}

/// Where the call puts their video.
#[derive(Clone)]
pub struct Sink(pub Arc<Video>);

impl VideoSink for Sink {
    fn playout(&self) -> async_channel::Sender<VideoFrame> {
        self.0.from_call.clone()
    }
}
