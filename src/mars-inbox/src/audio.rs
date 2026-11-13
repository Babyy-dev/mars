//! The microphone and the speakers, as a call wants them: 16 kHz mono, 60 ms frames, over
//! channels. Each is open only while its channel lives, so no device is held between calls.
//! (The devices are the session's defaults, through cpal: PipeWire's ALSA side.)

use std::f32::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Result, anyhow};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{I24, Sample, SampleFormat, U24};
use log::error;
use ringbuf::HeapRb;
use ringbuf::traits::{Consumer as _, Producer as _, Split as _};

pub const RATE: u32 = 16_000;
/// 60 ms.
pub const FRAME: usize = 960;

/// Linear resampling of `src` into `out`, the read position carried from block to block
/// so their seams don't click.
fn resample_into(src: &[i16], src_rate: u32, dst_rate: u32, pos: &mut f64, out: &mut Vec<i16>) {
    if src.is_empty() {
        return;
    }
    let step = src_rate as f64 / dst_rate as f64;
    let mut at = *pos;
    while at < src.len() as f64 {
        let i = at as usize;
        let a = src[i] as f64;
        let b = src.get(i + 1).map_or(a, |&next| next as f64);
        out.push((a + (b - a) * (at - i as f64)).round() as i16);
        at += step;
    }
    *pos = at - src.len() as f64;
}

fn default_config(device: &cpal::Device, input: bool) -> Result<(cpal::StreamConfig, SampleFormat)> {
    let supported = if input { device.default_input_config() } else { device.default_output_config() }
        .map_err(|e| anyhow!("audio device: {e}"))?;
    let format = supported.sample_format();
    Ok((supported.into(), format))
}

/// Every sample format a device may speak, for a stream builder generic over one.
macro_rules! for_format {
    ($format:expr, $build:ident) => {
        match $format {
            SampleFormat::I8 => $build!(i8),
            SampleFormat::I16 => $build!(i16),
            SampleFormat::I32 => $build!(i32),
            SampleFormat::U8 => $build!(u8),
            SampleFormat::U16 => $build!(u16),
            SampleFormat::U32 => $build!(u32),
            SampleFormat::I24 => $build!(I24),
            SampleFormat::U24 => $build!(U24),
            SampleFormat::F32 => $build!(f32),
            SampleFormat::F64 => $build!(f64),
            other => Err(anyhow!("unsupported sample format {other:?}")),
        }
    };
}

/// Opens the microphone: frames of it arrive on the channel until the receiver is dropped.
pub fn microphone() -> Result<async_channel::Receiver<Vec<i16>>> {
    let device = cpal::default_host().default_input_device().ok_or_else(|| anyhow!("no microphone"))?;
    let (config, format) = default_config(&device, true)?;
    let (rate, channels) = (config.sample_rate, config.channels as usize);
    let (frames, out) = async_channel::bounded::<Vec<i16>>(3);
    // The device's callback only fills a ring (it must never wait); a task does the rest.
    let (mut filled, mut ring) = HeapRb::<i16>::new(rate as usize).split();
    let alive = Arc::new(AtomicBool::new(true));

    let (drain, drain_alive) = (frames.clone(), alive.clone());
    tokio::spawn(async move {
        let mut block = vec![0i16; (rate as usize / 4).max(FRAME)];
        let mut pending: Vec<i16> = Vec::with_capacity(FRAME * 2);
        let mut pos = 0.0f64;
        while drain_alive.load(Ordering::Relaxed) && !drain.is_closed() {
            let n = ring.pop_slice(&mut block);
            if n == 0 {
                tokio::time::sleep(Duration::from_millis(5)).await;
                continue;
            }
            resample_into(&block[..n], rate, RATE, &mut pos, &mut pending);
            while pending.len() >= FRAME {
                let rest = pending.split_off(FRAME);
                // A full channel means the call can't keep up: this frame is lost, not queued.
                let _ = drain.try_send(std::mem::replace(&mut pending, rest));
            }
        }
    });

    // The stream can't leave the thread that made it: one thread owns it until the call ends.
    std::thread::spawn(move || {
        macro_rules! build {
            ($t:ty) => {{
                let mut mono: Vec<i16> = Vec::with_capacity(4096);
                device
                    .build_input_stream(
                        config.clone(),
                        move |data: &[$t], _| {
                            mono.clear();
                            for frame in data.chunks(channels) {
                                let sum: i32 = frame.iter().map(|&s| i16::from_sample(s) as i32).sum();
                                mono.push((sum / channels as i32) as i16);
                            }
                            let _ = filled.push_slice(&mono);
                        },
                        |e| error!("microphone: {e}"),
                        None,
                    )
                    .map_err(|e| anyhow!("{e}"))
            }};
        }
        let stream: Result<cpal::Stream> = for_format!(format, build);
        match stream.and_then(|stream| stream.play().map(|()| stream).map_err(|e| anyhow!("{e}"))) {
            Ok(_stream) => {
                while !frames.is_closed() {
                    std::thread::park_timeout(Duration::from_millis(250));
                }
            }
            Err(e) => error!("microphone: {e}"),
        }
        alive.store(false, Ordering::Relaxed);
    });
    Ok(out)
}

/// Opens the speakers: frames sent on the channel play until the sender is dropped.
pub fn speaker() -> Result<async_channel::Sender<Vec<i16>>> {
    let device = cpal::default_host().default_output_device().ok_or_else(|| anyhow!("no speakers"))?;
    let (config, format) = default_config(&device, false)?;
    let (rate, channels) = (config.sample_rate, config.channels as usize);
    let (mut filled, mut ring) = HeapRb::<i16>::new(rate as usize).split();
    let (frames, incoming) = async_channel::bounded::<Vec<i16>>(64);
    let done = Arc::new(AtomicBool::new(false));

    let drained = done.clone();
    tokio::spawn(async move {
        let mut resampled: Vec<i16> = Vec::with_capacity(4096);
        let mut pos = 0.0f64;
        while let Ok(frame) = incoming.recv().await {
            resampled.clear();
            resample_into(&frame, RATE, rate, &mut pos, &mut resampled);
            let _ = filled.push_slice(&resampled);
        }
        drained.store(true, Ordering::Relaxed);
    });

    std::thread::spawn(move || {
        macro_rules! build {
            ($t:ty) => {{
                device
                    .build_output_stream(
                        config.clone(),
                        move |data: &mut [$t], _| {
                            for frame in data.chunks_mut(channels) {
                                // Nothing to play is silence, not a wait.
                                let sample = <$t>::from_sample(ring.try_pop().unwrap_or(0));
                                frame.fill(sample);
                            }
                        },
                        |e| error!("speakers: {e}"),
                        None,
                    )
                    .map_err(|e| anyhow!("{e}"))
            }};
        }
        let stream: Result<cpal::Stream> = for_format!(format, build);
        match stream.and_then(|stream| stream.play().map(|()| stream).map_err(|e| anyhow!("{e}"))) {
            Ok(_stream) => {
                while !done.load(Ordering::Relaxed) {
                    std::thread::park_timeout(Duration::from_millis(250));
                }
            }
            Err(e) => error!("speakers: {e}"),
        }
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
    let out = speaker()?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampling_keeps_length_and_carries_its_position() {
        let src: Vec<i16> = (0..4800).map(|i| (i % 100) as i16).collect();
        let (mut pos, mut out) = (0.0, Vec::new());
        // 48 kHz -> 16 kHz in uneven blocks gives a third of the samples, whatever the blocks
        for block in src.chunks(700) {
            resample_into(block, 48_000, RATE, &mut pos, &mut out);
        }
        assert_eq!(out.len(), 1600);
        assert_eq!(out[1], src[3]);
        let (mut pos, mut up) = (0.0, Vec::new());
        resample_into(&out, RATE, 48_000, &mut pos, &mut up);
        assert!((4799..=4801).contains(&up.len()), "{}", up.len()); // (a third isn't exact in binary)
    }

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
