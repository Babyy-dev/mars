//! Voice messages of our own: recorded from the microphone, sent as WhatsApp plays them
//! (Opus in Ogg). The recording is ffmpeg's; it ends when told so on its input.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};
use log::warn;
use whatsapp_rust::UploadOptions;
use whatsapp_rust::download::MediaType;
use whatsapp_rust::media::{AudioOptions, audio_message};
use whatsapp_rust::prelude::*;
use whatsapp_rust::waproto::codec;

use super::{Wa, is_group, now_secs, presence};
use crate::store::{Message, status};

/// A recording nobody ended is ended for them.
const LONGEST: Duration = Duration::from_secs(10 * 60);
/// Shorter than this was a slip of the finger.
const SHORTEST: Duration = Duration::from_millis(700);
/// The bars WhatsApp draws for a voice message.
const BARS: usize = 64;

/// The recording under way.
pub struct Recording {
    chat: String,
    file: PathBuf,
    recorder: Child,
    since: Instant,
}

impl Drop for Recording {
    fn drop(&mut self) {
        let _ = self.recorder.kill();
        let _ = self.recorder.wait();
    }
}

pub async fn start(wa: &Wa, chat: &str) -> Result<()> {
    wa.client()?;
    let file = wa.media.join(format!("voice-{}.ogg", now_secs()));
    let recorder = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-f", "pulse", "-i", "default"])
        .args(["-ac", "1", "-ar", "48000", "-c:a", "libopus", "-b:a", "32k", "-application", "voip"])
        .args(["-t", &LONGEST.as_secs().to_string(), "-y"])
        .arg(&file)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| anyhow!("the recorder (ffmpeg) didn't start: {e}"))?;
    let recording = Recording { chat: chat.to_string(), file, recorder, since: Instant::now() };
    // One at a time: a recording still open is dropped for the new one.
    *wa.recording.lock().unwrap() = Some(recording);
    let _ = presence::typing(wa, chat, "recording").await;
    Ok(())
}

/// Ends the recording; sends it, or drops it. The new message's id, empty when dropped.
pub async fn stop(wa: &Wa, send: bool) -> Result<String> {
    let Some(mut recording) = wa.recording.lock().unwrap().take() else { bail!("nothing is being recorded") };
    let chat = recording.chat.clone();
    let _ = presence::typing(wa, &chat, "").await;
    let lasted = recording.since.elapsed();
    let file = recording.file.clone();
    if !send || lasted < SHORTEST {
        drop(recording);
        let _ = std::fs::remove_file(&file);
        return Ok(String::new());
    }
    // "q" is how ffmpeg is asked to finish the file properly.
    let finished = tokio::task::spawn_blocking(move || {
        if let Some(mut input) = recording.recorder.stdin.take() {
            let _ = input.write_all(b"q");
        }
        recording.recorder.wait().map(|status| status.success())
    })
    .await?;
    if !matches!(finished, Ok(true)) {
        warn!("voice: the recorder ended badly ({finished:?})");
    }
    let sent = send_voice(wa, &chat, &file, lasted).await;
    if sent.is_err() {
        let _ = std::fs::remove_file(&file);
    }
    sent
}

/// How loud the recording is along its length, as WhatsApp draws it: `BARS` values 0..=100.
fn waveform(file: &Path) -> Option<Vec<u8>> {
    let heard = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(file)
        .args(["-f", "s16le", "-ac", "1", "-ar", "8000", "-"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let samples: Vec<i16> = heard.stdout.chunks_exact(2).map(|pair| i16::from_le_bytes([pair[0], pair[1]])).collect();
    Some(bars(&samples))
}

fn bars(samples: &[i16]) -> Vec<u8> {
    if samples.is_empty() {
        return vec![0; BARS];
    }
    let loud: Vec<f32> = (0..BARS)
        .map(|bar| {
            let (from, to) = (bar * samples.len() / BARS, ((bar + 1) * samples.len() / BARS).max(bar * samples.len() / BARS + 1));
            let part = &samples[from.min(samples.len() - 1)..to.min(samples.len())];
            let sum: f32 = part.iter().map(|&s| (s as f32 / 32768.0).powi(2)).sum();
            (sum / part.len().max(1) as f32).sqrt()
        })
        .collect();
    let most = loud.iter().copied().fold(0.0_f32, f32::max);
    if most <= f32::EPSILON {
        return vec![0; BARS];
    }
    loud.iter().map(|level| (level / most * 100.0).round() as u8).collect()
}

async fn send_voice(wa: &Wa, chat: &str, file: &Path, lasted: Duration) -> Result<String> {
    let to: Jid = chat.parse().map_err(|e| anyhow!("bad chat id {chat}: {e}"))?;
    let client = wa.client()?;
    let read = file.to_path_buf();
    let (bytes, drawn) = tokio::task::spawn_blocking(move || (std::fs::read(&read), waveform(&read))).await?;
    let bytes = bytes?;
    if bytes.is_empty() {
        bail!("nothing was recorded: is there a microphone?");
    }
    let uploaded =
        client.upload(bytes, MediaType::Audio, UploadOptions::default()).await.map_err(|e| anyhow!("upload: {e}"))?;
    let mut options = AudioOptions::default()
        .with_mimetype("audio/ogg; codecs=opus")
        .with_ptt(true)
        .with_duration_seconds(lasted.as_secs().max(1) as u32);
    if let Some(drawn) = drawn {
        options = options.with_waveform(drawn);
    }
    let mut message = audio_message(uploaded, options);
    // (no "streaming sidecar": whatsapp-rust lays it out unlike WhatsApp; see media::send_file)
    if let Some(audio) = message.audio_message.as_option_mut() {
        audio.streaming_sidecar = None;
    }
    let raw = codec::message_to_vec(&message);
    let sent = client.send_message(to, message).await.map_err(|e| anyhow!("{e}"))?;
    let id = sent.message_id.to_string();
    let stored = Message {
        chat,
        id: &id,
        sender: "",
        sender_name: "",
        from_me: true,
        ts: now_secs(),
        kind: "voice",
        text: "Voice message",
        quoted: "",
        status: status::SENT,
        raw: Some(&raw),
    };
    wa.store.add_message(&stored, is_group(chat), true)?;
    wa.store.set_media(chat, &id, &file.to_string_lossy())?;
    if let (Some(bus), Ok(Some(shown))) = (wa.bus(), wa.store.message(chat, &id)) {
        bus.message(chat, shown).await;
    }
    wa.notes.forget(chat).await;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_bars() {
        assert_eq!(bars(&[]), vec![0; BARS]);
        assert_eq!(bars(&[0; 800]), vec![0; BARS]);
        // quiet, then loud: the bars follow, the loudest at 100
        let mut samples = vec![1000_i16; 4000];
        samples.extend(vec![20000_i16; 4000]);
        let drawn = bars(&samples);
        assert_eq!(drawn.len(), BARS);
        assert_eq!(drawn[BARS - 1], 100);
        assert!(drawn[0] > 0 && drawn[0] < 10);
        // fewer samples than bars still draws
        assert_eq!(bars(&[5000; 10]).len(), BARS);
    }
}
