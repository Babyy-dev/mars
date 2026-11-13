//! The microphone and the speakers, as a call wants them: 16 kHz mono, 60 ms frames, over
//! channels. Each is a PipeWire stream of its own (pw-record, pw-play: PipeWire converts the
//! rate and the channels), open only while its channel lives, so no device is held between
//! calls. While a call lasts, EchoCancel puts PipeWire's echo canceller between it and the
//! devices, so the other side doesn't hear themselves back from the laptop's speakers; the
//! call's streams are aimed at it as they open (one moved there after it opened would be
//! taken back by whatever moves new streams, such as an equaliser).

use std::f32::consts::TAU;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Result, anyhow};
use log::warn;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

pub const RATE: u32 = 16_000;
/// 60 ms.
pub const FRAME: usize = 960;

/// A PipeWire stream of the call's format: pw-record or pw-play, raw, on stdout or stdin,
/// aimed at `target` (a node's name) or wherever PipeWire puts new streams.
fn pw_cat(tool: &str, target: Option<&str>, latency_ms: u32) -> Command {
    let mut command = Command::new(tool);
    command.args(["--raw", "--rate", &RATE.to_string(), "--channels", "1", "--format", "s16"]);
    command.args(["--latency", &format!("{latency_ms}ms")]);
    // named for what it is wherever streams are listed; a call's role (others may duck)
    command.args(["-P", "{ media.role = \"Communication\" application.name = \"WhatsApp call\" }"]);
    if let Some(target) = target {
        command.args(["--target", target]);
    }
    command.arg("-").kill_on_drop(true).stderr(Stdio::null());
    command
}

/// Opens the microphone (`target`: a source's name, else the default): frames of it arrive
/// on the channel until the receiver is dropped.
pub fn microphone(target: Option<&str>) -> Result<async_channel::Receiver<Vec<i16>>> {
    let mut child = pw_cat("pw-record", target, 20)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| anyhow!("microphone: {e}"))?;
    let mut stdout = child.stdout.take().ok_or_else(|| anyhow!("microphone: no output"))?;
    let (frames, out) = async_channel::bounded::<Vec<i16>>(3);
    tokio::spawn(async move {
        let _child = child; // (killed when this ends)
        let mut bytes = vec![0u8; FRAME * 2];
        let (mut count, mut peak) = (0u64, 0u16);
        while !frames.is_closed() {
            if let Err(e) = stdout.read_exact(&mut bytes).await {
                warn!("microphone: {e}");
                break;
            }
            let frame: Vec<i16> = bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
            count += 1;
            peak = peak.max(frame.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0));
            // A full channel means the call can't keep up: this frame is lost, not queued.
            let _ = frames.try_send(frame);
        }
        log::info!("microphone: {count} frames, loudest {peak}");
    });
    Ok(out)
}

/// Opens the speakers (`target`: a sink's name, else the default): frames sent on the
/// channel play until the sender is dropped.
pub fn speaker(target: Option<&str>) -> Result<async_channel::Sender<Vec<i16>>> {
    let mut child = pw_cat("pw-play", target, 40)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|e| anyhow!("speakers: {e}"))?;
    let mut stdin = child.stdin.take().ok_or_else(|| anyhow!("speakers: no input"))?;
    let (frames, incoming) = async_channel::bounded::<Vec<i16>>(64);
    tokio::spawn(async move {
        let _child = child;
        let mut bytes = Vec::with_capacity(FRAME * 2);
        let (mut count, mut peak) = (0u64, 0u16);
        while let Ok(frame) = incoming.recv().await {
            count += 1;
            peak = peak.max(frame.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0));
            bytes.clear();
            bytes.extend(frame.iter().flat_map(|s| s.to_le_bytes()));
            if stdin.write_all(&bytes).await.is_err() {
                break;
            }
        }
        log::info!("speakers: {count} frames, loudest {peak}");
    });
    Ok(frames)
}

/// One period of the ring, as frames: two soft notes, then quiet.
fn ring_frames() -> Vec<Vec<i16>> {
    const PERIOD_S: f32 = 3.0;
    const NOTES: [(f32, f32, f32); 2] = [(0.0, 0.42, 784.0), (0.5, 0.55, 987.8)]; // (start, length, Hz)
    let total = (PERIOD_S * RATE as f32) as usize / FRAME * FRAME;
    let mut samples = vec![0i16; total];
    for (start, length, hz) in NOTES {
        let (first, count) = ((start * RATE as f32) as usize, (length * RATE as f32) as usize);
        for i in 0..count {
            let t = i as f32 / RATE as f32;
            // A quick rise and a long fall: a struck note, not a beep.
            let envelope = (t / 0.012).min(1.0) * (-4.5 * t / length).exp();
            let tone = (TAU * hz * t).sin() + 0.35 * (TAU * hz * 2.0 * t).sin();
            samples[first + i] = (tone * envelope * 5200.0) as i16;
        }
    }
    samples.chunks(FRAME).map(<[i16]>::to_vec).collect()
}

/// Rings on the speakers until the returned guard is dropped.
pub struct Ring(Arc<AtomicBool>);

impl Drop for Ring {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

pub fn ring() -> Result<Ring> {
    let out = speaker(None)?;
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    tokio::spawn(async move {
        let frames = ring_frames();
        let mut every = tokio::time::interval(Duration::from_millis(60));
        'ringing: loop {
            for frame in &frames {
                every.tick().await;
                if stopped.load(Ordering::Relaxed) || out.send(frame.clone()).await.is_err() {
                    break 'ringing;
                }
            }
        }
    });
    Ok(Ring(stop))
}

/// PipeWire's echo canceller (WebRTC's), for as long as this lives: a microphone
/// (`MICROPHONE`) and a speaker (`SPEAKER`) of its own in front of the session's, for the
/// call's streams to open on. The session's defaults are never changed: whatever follows
/// them (an equaliser such as EasyEffects) would follow them into the canceller and around in
/// a loop, leaving the real speaker and microphone out. Dropped, it goes. One a crash left
/// behind is cleared by the next (and at start). MARS_INBOX_ECHO_CANCEL=off: never.
pub struct EchoCancel {
    module: String,
}

const AEC_SINK: &str = "mars_call_out";
const AEC_SOURCE: &str = "mars_call_mic";

impl EchoCancel {
    pub const SPEAKER: &str = AEC_SINK;
    pub const MICROPHONE: &str = AEC_SOURCE;

    pub fn start() -> Option<EchoCancel> {
        clear_left_behind();
        if std::env::var("MARS_INBOX_ECHO_CANCEL").is_ok_and(|v| v == "off") {
            return None;
        }
        let sink = pactl(&["get-default-sink"])?;
        let source = pactl(&["get-default-source"])?;
        if sink.is_empty() || source.is_empty() {
            return None;
        }
        let module = pactl(&[
            "load-module",
            "module-echo-cancel",
            "aec_method=webrtc",
            &format!("source_name={AEC_SOURCE}"),
            &format!("sink_name={AEC_SINK}"),
            &format!("source_master={source}"),
            &format!("sink_master={sink}"),
        ])?;
        log::info!("echo cancelling on ({source} / {sink})");
        Some(EchoCancel { module })
    }
}

impl Drop for EchoCancel {
    fn drop(&mut self) {
        pactl(&["unload-module", &self.module]);
        log::info!("echo cancelling off");
    }
}

/// Where an older daemon wrote down the defaults it changed (to put back after a crash).
fn kept_defaults() -> std::path::PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("mars-inbox/echo-cancel-defaults")
}

fn pactl(args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("pactl").args(args).stdin(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// An echo canceller of ours a crash left loaded: gone (and the defaults an older daemon
/// changed for one, put back).
pub fn clear_left_behind() {
    if let Ok(kept) = std::fs::read_to_string(kept_defaults()) {
        let mut lines = kept.lines();
        if let (Some(sink), Some(source)) = (lines.next(), lines.next()) {
            if pactl(&["get-default-sink"]).as_deref() == Some(AEC_SINK) {
                pactl(&["set-default-sink", sink]);
            }
            if pactl(&["get-default-source"]).as_deref() == Some(AEC_SOURCE) {
                pactl(&["set-default-source", source]);
            }
        }
        let _ = std::fs::remove_file(kept_defaults());
    }
    let Some(modules) = pactl(&["list", "short", "modules"]) else { return };
    for line in modules.lines().filter(|l| l.contains("module-echo-cancel") && l.contains(AEC_SINK)) {
        if let Some(id) = line.split_whitespace().next() {
            pactl(&["unload-module", id]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ring_is_whole_frames_and_not_loud() {
        let frames = ring_frames();
        assert_eq!(frames.len(), 50);
        assert!(frames.iter().all(|frame| frame.len() == FRAME));
        let peak = frames.iter().flatten().map(|s| s.unsigned_abs()).max().unwrap();
        assert!(peak > 2000 && peak < 9000, "peak {peak}");
        // it ends in quiet
        assert!(frames.last().unwrap().iter().all(|&s| s == 0));
    }
}
