use std::fs::File;
use std::io::Write;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::Duration;
use std::time::Instant;

use mars_link_display::mode::OutputMode;
use mars_link_display::record::FrameHeader;
use mars_link_display::stream::Command;
use mars_link_display::stream::FrameSink;
use mars_link_display::stream::Stream;
use mars_link_display::stream::StreamConfig;
use mars_link_pointer::Display;

const USAGE: &str = "usage: capture_probe OUTPUT WIDTHxHEIGHT DENSITY SECONDS FILE.h264";
const STREAM: u32 = 1;

struct FileSink {
    file: Arc<Mutex<File>>,
    shown: mpsc::Sender<(u32, bool, usize)>,
}

impl FrameSink for FileSink {
    fn send(&self, message: Vec<u8>) -> bool {
        let Some((header, access_unit)) = FrameHeader::read(&message) else {
            return false;
        };
        let written = self
            .file
            .lock()
            .is_ok_and(|mut file| file.write_all(access_unit).is_ok());
        self.shown
            .send((header.frame, header.keyframe, access_unit.len()))
            .ok();
        written
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [output, size, density, seconds, path] = arguments.as_slice() else {
        return Err(USAGE.into());
    };
    let (width, height) = size.split_once('x').ok_or(USAGE)?;
    let display = Display::new(width.parse()?, height.parse()?, 0, density.parse()?)?;
    let config = StreamConfig {
        output: output.clone(),
        mode: OutputMode::for_display(&display),
        stream: STREAM,
        shown: true,
    };
    let (shown, frames) = mpsc::channel();
    let sink = FileSink {
        file: Arc::new(Mutex::new(File::create(path)?)),
        shown,
    };
    let (ended, end) = mpsc::channel();
    let stream = Stream::start(config, sink, move |why| {
        ended.send(why).ok();
    })?;
    let until = Instant::now() + Duration::from_secs(seconds.parse()?);
    let (mut count, mut keyframes, mut bytes) = (0_u32, 0_u32, 0_usize);
    while Instant::now() < until {
        if let Ok(why) = end.try_recv() {
            log::error!("the stream ended: {why:?}");
            break;
        }
        if let Ok((frame, keyframe, size)) = frames.recv_timeout(Duration::from_millis(100)) {
            stream.tell(Command::Ack {
                stream: STREAM,
                frame,
            });
            count += 1;
            keyframes += u32::from(keyframe);
            bytes += size;
        }
    }
    drop(stream);
    log::info!("{count} frames ({keyframes} keyframes), {bytes} bytes, written to {path}");
    Ok(())
}
