use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;
use std::time::Instant;

use mars_link_pointer::Event;
use reis::PendingRequestResult;
use reis::ei;
use reis::ei::handshake::ContextType;
use reis::event::DeviceCapability;
use reis::event::EiEvent;
use reis::event::EiEventConverter;
use reis::handshake::EiHandshaker;
use reis::handshake::HandshakeResp;
use rustix::event::PollFd;
use rustix::event::PollFlags;
use rustix::event::Timespec;
use tokio::sync::oneshot;

use crate::universal::driver::Backlog;
use crate::universal::driver::Input;
use crate::universal::driver::Read;

const NAME: &str = "mars-link";
const POLL_EVERY: Duration = Duration::from_millis(100);
const ALIVE_EVERY: Duration = Duration::from_millis(100);
const HANDSHAKE_LIMIT: Duration = Duration::from_secs(2);

#[derive(Debug, thiserror::Error)]
enum ReadError {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("{0}")]
    Ei(#[from] reis::Error),
    #[error("the input server sent something unreadable")]
    Unreadable,
    #[error("the input server did not answer the handshake")]
    NoHandshake,
    #[error("the input server disconnected")]
    Disconnected,
}

pub(crate) struct Reader {
    pub(crate) session: u64,
    pub(crate) inputs: mpsc::Sender<Input>,
    pub(crate) backlog: Backlog,
    pub(crate) ready: oneshot::Sender<()>,
    pub(crate) stop: Arc<AtomicBool>,
}

impl Reader {
    pub(crate) fn spawn(self, eis: OwnedFd) -> io::Result<()> {
        thread::Builder::new()
            .name("mars-link-ei".into())
            .spawn(move || self.run(eis))?;
        Ok(())
    }

    fn run(self, eis: OwnedFd) {
        let (session, inputs) = (self.session, self.inputs.clone());
        match self.read(eis) {
            Ok(()) => log::debug!("the input reader stopped"),
            Err(error) => log::warn!("the input reader ended: {error}"),
        }
        inputs
            .send(Input::Read {
                session,
                read: Read::Ended,
            })
            .ok();
    }

    fn read(self, eis: OwnedFd) -> Result<(), ReadError> {
        let Reader {
            session,
            inputs,
            backlog,
            ready,
            stop,
        } = self;
        let tell = |read: Read| inputs.send(Input::Read { session, read }).is_ok();
        let context = ei::Context::new(UnixStream::from(eis))?;
        let answered = handshake(&context, &stop)?;
        let mut converter = EiEventConverter::new(&context, answered);
        let mut ready = Some(ready);
        let mut scroll = Scroll::default();
        let mut alive_at = Instant::now();
        loop {
            if stop.load(Ordering::Relaxed) {
                return Ok(());
            }
            while let Some(pending) = context.pending_event() {
                converter
                    .handle_event(request(pending)?)
                    .map_err(reis::Error::from)?;
            }
            while let Some(event) = converter.next_event() {
                let Some(read) = translate(event, &mut scroll, &mut ready)? else {
                    continue;
                };
                if let Read::Input(input, _) = &read
                    && !backlog.admit(input)
                {
                    continue;
                }
                if !tell(read) {
                    return Ok(());
                }
            }
            context.flush().map_err(io::Error::from)?;
            if alive_at.elapsed() >= ALIVE_EVERY {
                alive_at = Instant::now();
                if !tell(Read::Alive) {
                    return Ok(());
                }
            }
            if readable(&context)? {
                context.read()?;
            }
        }
    }
}

fn request(pending: PendingRequestResult<ei::Event>) -> Result<ei::Event, ReadError> {
    match pending {
        PendingRequestResult::Request(event) => Ok(event),
        PendingRequestResult::ParseError(_) | PendingRequestResult::InvalidObject(_) => {
            Err(ReadError::Unreadable)
        }
    }
}

fn readable(context: &ei::Context) -> io::Result<bool> {
    let timeout = Timespec::try_from(POLL_EVERY).map_err(io::Error::other)?;
    let mut fds = [PollFd::new(context, PollFlags::IN)];
    let ready = rustix::io::retry_on_intr(|| rustix::event::poll(&mut fds, Some(&timeout)))?;
    Ok(ready > 0)
}

fn handshake(context: &ei::Context, stop: &AtomicBool) -> Result<HandshakeResp, ReadError> {
    let mut handshaker = EiHandshaker::new(NAME, ContextType::Receiver);
    let deadline = Instant::now() + HANDSHAKE_LIMIT;
    loop {
        if Instant::now() >= deadline || stop.load(Ordering::Relaxed) {
            return Err(ReadError::NoHandshake);
        }
        if !readable(context)? {
            continue;
        }
        context.read()?;
        while let Some(pending) = context.pending_event() {
            let answered = handshaker
                .handle_event(request(pending)?)
                .map_err(reis::Error::from)?;
            if let Some(answered) = answered {
                return Ok(answered);
            }
        }
    }
}

fn translate(
    event: EiEvent,
    scroll: &mut Scroll,
    ready: &mut Option<oneshot::Sender<()>>,
) -> Result<Option<Read>, ReadError> {
    let input = match event {
        EiEvent::SeatAdded(added) => {
            added.seat.bind_capabilities(
                DeviceCapability::Pointer
                    | DeviceCapability::Keyboard
                    | DeviceCapability::Scroll
                    | DeviceCapability::Button,
            );
            if let Some(ready) = ready.take() {
                ready.send(()).ok();
            }
            return Ok(None);
        }
        EiEvent::Disconnected(_) => return Err(ReadError::Disconnected),
        EiEvent::DeviceStartEmulating(_) => return Ok(Some(Read::Emulating(true))),
        EiEvent::DeviceStopEmulating(_) => return Ok(Some(Read::Emulating(false))),
        EiEvent::PointerMotion(motion) => Event::Motion {
            dx: f64::from(motion.dx),
            dy: f64::from(motion.dy),
        },
        EiEvent::Button(button) => Event::Button {
            code: button.button,
            pressed: button.state == ei::button::ButtonState::Press,
        },
        EiEvent::KeyboardKey(key) => Event::Key {
            code: key.key,
            pressed: key.state == ei::keyboard::KeyState::Press,
        },
        EiEvent::ScrollDelta(delta) => {
            scroll.delta(f64::from(delta.dx), f64::from(delta.dy));
            return Ok(None);
        }
        EiEvent::ScrollDiscrete(steps) => {
            scroll.steps(steps.discrete_dx, steps.discrete_dy);
            return Ok(None);
        }
        EiEvent::Frame(_) => match scroll.frame() {
            Some(event) => event,
            None => return Ok(None),
        },
        _ => return Ok(None),
    };
    Ok(Some(Read::Input(input, Instant::now())))
}

#[derive(Debug, Default)]
struct Scroll {
    delta: (f64, f64),
    steps: (i32, i32),
}

impl Scroll {
    fn delta(&mut self, dx: f64, dy: f64) {
        self.delta.0 += dx;
        self.delta.1 += dy;
    }

    fn steps(&mut self, dx: i32, dy: i32) {
        self.steps.0 = self.steps.0.saturating_add(dx);
        self.steps.1 = self.steps.1.saturating_add(dy);
    }

    fn frame(&mut self) -> Option<Event> {
        let Scroll { delta, steps } = std::mem::take(self);
        if steps != (0, 0) {
            Some(Event::ScrollSteps {
                dx: steps.0,
                dy: steps.1,
            })
        } else if delta != (0.0, 0.0) {
            Some(Event::Scroll {
                dx: delta.0,
                dy: delta.1,
            })
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_carries_steps_when_it_has_them_and_never_both() {
        let mut scroll = Scroll::default();
        assert_eq!(scroll.frame(), None);
        scroll.delta(0.0, 7.5);
        scroll.steps(0, 120);
        assert_eq!(scroll.frame(), Some(Event::ScrollSteps { dx: 0, dy: 120 }));
        assert_eq!(scroll.frame(), None);
        scroll.delta(1.0, 2.0);
        scroll.delta(1.0, 2.0);
        assert_eq!(scroll.frame(), Some(Event::Scroll { dx: 2.0, dy: 4.0 }));
    }
}
