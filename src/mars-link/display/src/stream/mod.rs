pub mod encoder;
pub mod pictures;
mod pointing;
mod running;
mod stylus;
mod wayland;

use std::os::fd::OwnedFd;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::thread;

use rustix::event::EventfdFlags;

use crate::mode::OutputMode;
use crate::touch::Input;

const WAKE: u64 = 1;

#[derive(Debug, thiserror::Error)]
pub enum StreamError {
    #[error("no Wayland connection: {0}")]
    Connect(#[from] wayland_client::ConnectError),
    #[error("Wayland: {0}")]
    Wayland(String),
    #[error("Hyprland doesn't offer {0}")]
    Missing(&'static str),
    #[error("no screen named {0} appeared")]
    NoOutput(String),
    #[error("the screen stopped being captured")]
    Gone,
    #[error("the screen changed size")]
    Resized,
    #[error("no buffer format both Hyprland and the encoder take")]
    NoFormat,
    #[error(transparent)]
    Picture(#[from] pictures::PictureError),
    #[error(transparent)]
    Encoder(#[from] encoder::EncoderError),
    #[error("{0}")]
    Os(#[from] rustix::io::Errno),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamConfig {
    pub output: String,
    pub mode: OutputMode,
    pub stream: u32,
    pub shown: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Ready,
    Ack { stream: u32, frame: u32 },
    Input(Input),
}

pub trait FrameSink: Send + 'static {
    fn send(&self, message: Vec<u8>) -> bool;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    Stopped,
    Failed(String),
}

pub struct Stream {
    commands: mpsc::Sender<Command>,
    waker: Arc<OwnedFd>,
    stop: Arc<AtomicBool>,
}

impl Stream {
    pub fn start(
        config: StreamConfig,
        sink: impl FrameSink,
        ended: impl FnOnce(Ended) + Send + 'static,
    ) -> Result<Stream, StreamError> {
        let waker = Arc::new(rustix::event::eventfd(
            0,
            EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK,
        )?);
        let stop = Arc::new(AtomicBool::new(false));
        let (commands, heard) = mpsc::channel();
        let parts = running::Parts {
            config,
            commands: heard,
            waker: Arc::clone(&waker),
            stop: Arc::clone(&stop),
        };
        thread::Builder::new()
            .name("mars-link display".to_owned())
            .spawn(move || {
                let end = match running::run(parts, &sink) {
                    Ok(()) => Ended::Stopped,
                    Err(error) => {
                        log::warn!("the display stream ended: {error}");
                        Ended::Failed(error.to_string())
                    }
                };
                ended(end);
            })?;
        Ok(Stream {
            commands,
            waker,
            stop,
        })
    }

    pub fn tell(&self, command: Command) {
        if self.commands.send(command).is_ok() {
            wake(&self.waker);
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        wake(&self.waker);
    }
}

fn wake(waker: &OwnedFd) {
    rustix::io::write(waker, &WAKE.to_ne_bytes()).ok();
}
