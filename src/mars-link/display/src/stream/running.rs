use std::os::fd::AsFd;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::Duration;
use std::time::Instant;

use rustix::event::PollFd;
use rustix::event::PollFlags;
use rustix::time::ClockId;
use wayland_client::Connection;
use wayland_client::EventQueue;
use wayland_client::Proxy;
use wayland_client::QueueHandle;
use wayland_client::globals::GlobalList;
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_shm::WlShm;
use wayland_protocols::ext::image_capture_source::v1::client::ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_frame_v1::ExtImageCopyCaptureFrameV1;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::ExtImageCopyCaptureManagerV1;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::Options;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_session_v1::ExtImageCopyCaptureSessionV1;
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::Flags;
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1;

use super::Command;
use super::FrameSink;
use super::StreamConfig;
use super::StreamError;
use super::encoder::Encoder;
use super::encoder::Picture;
use super::encoder::importable_modifiers;
use super::pictures::ABGR8888;
use super::pictures::ARGB8888;
use super::pictures::DmaPicture;
use super::pictures::GbmAllocator;
use super::pictures::Pixels;
use super::pictures::Slot;
use super::pictures::XBGR8888;
use super::pictures::XRGB8888;
use super::pictures::allocate_shared;
use super::pictures::encoder_fourcc;
use super::pictures::memory_format;
use super::pointing::Pointing;
use super::stylus::Stylus;
use super::wayland::Capturing;
use super::wayland::Constraints;
use super::wayland::Failure;
use super::wayland::Outcome;
use super::wayland::shm_format;
use crate::pump::Ask;
use crate::pump::Pump;
use crate::touch::Gestures;

const SLOTS: usize = 4;
const TICK: Duration = Duration::from_millis(50);
const OUTPUT_WAIT: Duration = Duration::from_secs(3);
const OUTPUT_RETRY: Duration = Duration::from_millis(100);
const CONSTRAINTS_WAIT: Duration = Duration::from_secs(3);
const OUTPUT_VERSION: u32 = 4;
const SHM_FORMATS: [u32; 4] = [XRGB8888, ARGB8888, XBGR8888, ABGR8888];
const DRI: &str = "/dev/dri";
const RENDER_NODE_PREFIX: &str = "renderD";
const MICROS_PER_SECOND: u64 = 1_000_000;
const NANOS_PER_MICRO: u64 = 1_000;
const MILLIS_PER_SECOND: u64 = 1_000;
const NANOS_PER_MILLI: u64 = 1_000_000;

pub(super) struct Parts {
    pub(super) config: StreamConfig,
    pub(super) commands: mpsc::Receiver<Command>,
    pub(super) waker: Arc<OwnedFd>,
    pub(super) stop: Arc<AtomicBool>,
}

struct CaptureSlot {
    slot: Slot,
    buffer: WlBuffer,
}

struct Globals {
    sources: ExtOutputImageCaptureSourceManagerV1,
    copies: ExtImageCopyCaptureManagerV1,
    shm: WlShm,
    dmabuf: Option<ZwpLinuxDmabufV1>,
    seat: Option<WlSeat>,
    pointers: Option<ZwlrVirtualPointerManagerV1>,
}

struct Link {
    connection: Connection,
    list: GlobalList,
    queue: EventQueue<Capturing>,
    qh: QueueHandle<Capturing>,
    state: Capturing,
}

impl Link {
    fn open() -> Result<Self, StreamError> {
        let connection = Connection::connect_to_env()?;
        let (list, queue) = registry_queue_init::<Capturing>(&connection).map_err(wayland_error)?;
        let qh = queue.handle();
        Ok(Link {
            connection,
            list,
            queue,
            qh,
            state: Capturing::default(),
        })
    }

    fn roundtrip(&mut self) -> Result<(), StreamError> {
        self.queue
            .roundtrip(&mut self.state)
            .map_err(wayland_error)?;
        Ok(())
    }
}

struct Running<'a, S: FrameSink> {
    parts: Parts,
    sink: &'a S,
    link: Link,
    session: ExtImageCopyCaptureSessionV1,
    size: (u32, u32),
    slots: Vec<CaptureSlot>,
    encoder: Encoder,
    pump: Pump,
    pending: Option<(ExtImageCopyCaptureFrameV1, usize)>,
    pointing: Option<Pointing>,
    stylus: Option<Stylus>,
    gestures: Gestures,
}

pub(super) fn run(parts: Parts, sink: &impl FrameSink) -> Result<(), StreamError> {
    let mut link = Link::open()?;
    let globals = bind_globals(&link.list, &link.qh)?;
    let output = find_output(&mut link, &parts.config.output)?;
    let source = globals.sources.create_source(&output, &link.qh, ());
    let session = globals
        .copies
        .create_session(&source, Options::PaintCursors, &link.qh, ());
    let constraints = wait_for_constraints(&mut link)?;
    let size = constraints
        .size
        .ok_or(StreamError::Missing("a buffer size"))?;
    let (slots, encoder) = buffers(&mut link, &globals, &constraints, size, &parts.waker)?;
    let pointing = virtual_pointer(&globals, &output, &link.qh, &parts.config, size);
    let stylus = Stylus::new(&parts.config.output, size, parts.config.mode.scale())
        .inspect_err(|error| log::warn!("no pen for {}: {error}", parts.config.output))
        .ok();
    let pump = pump_for(&parts.config, size)?;
    log::info!("capturing {} at {}x{}", parts.config.output, size.0, size.1);
    let mut running = Running {
        parts,
        sink,
        link,
        session,
        size,
        slots,
        encoder,
        pump,
        pending: None,
        pointing,
        stylus,
        gestures: Gestures::default(),
    };
    let ended = running.run();
    if let Some(stylus) = &mut running.stylus {
        stylus.leave();
    }
    if let Some(pointing) = &running.pointing {
        pointing.play(&running.gestures.stop(), monotonic_ms());
    }
    running.session.destroy();
    source.destroy();
    running.link.connection.flush().ok();
    ended
}

fn pump_for(config: &StreamConfig, (width, height): (u32, u32)) -> Result<Pump, StreamError> {
    Ok(Pump::new(
        config.stream,
        u16::try_from(width).map_err(|_| StreamError::Resized)?,
        u16::try_from(height).map_err(|_| StreamError::Resized)?,
        config.shown,
        Instant::now(),
    ))
}

fn buffers(
    link: &mut Link,
    globals: &Globals,
    constraints: &Constraints,
    size: (u32, u32),
    waker: &Arc<OwnedFd>,
) -> Result<(Vec<CaptureSlot>, Encoder), StreamError> {
    let waker = Arc::clone(waker);
    let woken = move || super::wake(&waker);
    match gpu_slots(link, globals, constraints, size, woken.clone()) {
        Ok(ready) => {
            log::info!("capturing into GPU buffers");
            Ok(ready)
        }
        Err(error) => {
            log::info!("capturing into shared memory: {error}");
            shared_slots(link, globals, constraints, size, woken)
        }
    }
}

fn wayland_error(error: impl std::fmt::Display) -> StreamError {
    StreamError::Wayland(error.to_string())
}

fn bind_globals(list: &GlobalList, qh: &QueueHandle<Capturing>) -> Result<Globals, StreamError> {
    Ok(Globals {
        sources: list
            .bind(qh, 1..=1, ())
            .map_err(|_| StreamError::Missing("ext-output-image-capture-source"))?,
        copies: list
            .bind(qh, 1..=1, ())
            .map_err(|_| StreamError::Missing("ext-image-copy-capture"))?,
        shm: list
            .bind(qh, 1..=1, ())
            .map_err(|_| StreamError::Missing("wl_shm"))?,
        dmabuf: list.bind(qh, 3..=4, ()).ok(),
        seat: list.bind(qh, 1..=1, ()).ok(),
        pointers: list.bind(qh, 1..=2, ()).ok(),
    })
}

fn find_output(link: &mut Link, name: &str) -> Result<WlOutput, StreamError> {
    let started = Instant::now();
    let mut bound: Vec<u32> = Vec::new();
    let mut outputs: Vec<WlOutput> = Vec::new();
    loop {
        let fresh: Vec<(u32, u32)> = link.list.contents().with_list(|globals| {
            globals
                .iter()
                .filter(|global| global.interface == WlOutput::interface().name)
                .filter(|global| !bound.contains(&global.name))
                .map(|global| (global.name, global.version))
                .collect()
        });
        for (global, version) in fresh {
            bound.push(global);
            let output =
                link.list
                    .registry()
                    .bind(global, version.min(OUTPUT_VERSION), &link.qh, ());
            outputs.push(output);
        }
        link.roundtrip()?;
        let named = |output: &&WlOutput| {
            link.state
                .output_names
                .get(&output.id())
                .is_some_and(|named| named == name)
        };
        if let Some(output) = outputs.iter().find(named) {
            return Ok(output.clone());
        }
        if started.elapsed() >= OUTPUT_WAIT {
            return Err(StreamError::NoOutput(name.to_owned()));
        }
        std::thread::sleep(OUTPUT_RETRY);
    }
}

fn wait_for_constraints(link: &mut Link) -> Result<Constraints, StreamError> {
    let started = Instant::now();
    loop {
        link.roundtrip()?;
        if link.state.stopped {
            return Err(StreamError::Gone);
        }
        if let Some(constraints) = &link.state.constraints {
            return Ok(constraints.clone());
        }
        if started.elapsed() >= CONSTRAINTS_WAIT {
            return Err(StreamError::Missing("buffer constraints"));
        }
        std::thread::sleep(OUTPUT_RETRY);
    }
}

fn gpu_format(constraints: &Constraints) -> Result<(u32, Vec<u64>), StreamError> {
    constraints
        .dmabuf_formats
        .iter()
        .find_map(|(format, offered)| {
            let importable = importable_modifiers(encoder_fourcc(*format)?);
            let common: Vec<u64> = offered
                .iter()
                .copied()
                .filter(|modifier| importable.contains(modifier))
                .collect();
            (!common.is_empty()).then_some((*format, common))
        })
        .ok_or(StreamError::NoFormat)
}

fn gpu_buffer(
    dmabuf: &ZwpLinuxDmabufV1,
    picture: &DmaPicture,
    qh: &QueueHandle<Capturing>,
) -> Result<WlBuffer, StreamError> {
    let params = dmabuf.create_params(qh, ());
    for (index, plane) in (0_u32..).zip(&picture.planes) {
        let (high, low) = split_modifier(picture.modifier);
        params.add(
            plane.fd.as_fd(),
            index,
            plane.offset,
            plane.stride,
            high,
            low,
        );
    }
    let buffer = params.create_immed(
        i32::try_from(picture.width).map_err(|_| StreamError::Resized)?,
        i32::try_from(picture.height).map_err(|_| StreamError::Resized)?,
        picture.format,
        Flags::empty(),
        qh,
        (),
    );
    params.destroy();
    Ok(buffer)
}

fn gpu_slots(
    link: &mut Link,
    globals: &Globals,
    constraints: &Constraints,
    (width, height): (u32, u32),
    woken: impl Fn() + Send + Sync + 'static,
) -> Result<(Vec<CaptureSlot>, Encoder), StreamError> {
    let dmabuf = globals
        .dmabuf
        .as_ref()
        .ok_or(StreamError::Missing("linux-dmabuf"))?;
    let device = constraints
        .dmabuf_device
        .ok_or(StreamError::Missing("a dma-buf device"))?;
    let node = render_node(device).ok_or(StreamError::Missing("a render node"))?;
    let (format, modifiers) = gpu_format(constraints)?;
    let allocator = GbmAllocator::open(&node)?;
    let mut slots = Vec::with_capacity(SLOTS);
    for _ in 0..SLOTS {
        let picture = allocator.allocate(width, height, format, &modifiers)?;
        let buffer = gpu_buffer(dmabuf, &picture, &link.qh)?;
        slots.push(CaptureSlot {
            slot: Slot::gpu(picture)?,
            buffer,
        });
    }
    link.roundtrip()?;
    if link.state.buffer_failed {
        return Err(StreamError::Missing("GPU buffers it can write"));
    }
    let drm_format = match &slots[0].slot.pixels {
        Pixels::Gpu(picture) => picture.drm_format(),
        Pixels::Shared(_) => None,
    }
    .ok_or(StreamError::NoFormat)?;
    let encoder = Encoder::new(&Picture::DmaBuf { drm_format }, width, height, woken)?;
    Ok((slots, encoder))
}

fn split_modifier(modifier: u64) -> (u32, u32) {
    let high = u32::try_from(modifier >> 32).unwrap_or(u32::MAX);
    let low = u32::try_from(modifier & u64::from(u32::MAX)).unwrap_or(u32::MAX);
    (high, low)
}

fn shared_slots(
    link: &Link,
    globals: &Globals,
    constraints: &Constraints,
    (width, height): (u32, u32),
    woken: impl Fn() + Send + Sync + 'static,
) -> Result<(Vec<CaptureSlot>, Encoder), StreamError> {
    let format = SHM_FORMATS
        .into_iter()
        .find(|format| constraints.shm_formats.contains(format))
        .ok_or(StreamError::NoFormat)?;
    let memory = memory_format(format).ok_or(StreamError::NoFormat)?;
    let mut slots = Vec::with_capacity(SLOTS);
    for _ in 0..SLOTS {
        let picture = allocate_shared(width, height, format)?;
        let size = i32::try_from(picture.size).map_err(|_| StreamError::Resized)?;
        let pool = globals
            .shm
            .create_pool(picture.memory.as_fd(), size, &link.qh, ());
        let buffer = pool.create_buffer(
            0,
            i32::try_from(width).map_err(|_| StreamError::Resized)?,
            i32::try_from(height).map_err(|_| StreamError::Resized)?,
            i32::try_from(picture.stride).map_err(|_| StreamError::Resized)?,
            shm_format(format),
            &link.qh,
            (),
        );
        pool.destroy();
        slots.push(CaptureSlot {
            slot: Slot::shared(picture)?,
            buffer,
        });
    }
    let encoder = Encoder::new(&Picture::Memory { format: memory }, width, height, woken)?;
    Ok((slots, encoder))
}

fn virtual_pointer(
    globals: &Globals,
    output: &WlOutput,
    qh: &QueueHandle<Capturing>,
    config: &StreamConfig,
    extent: (u32, u32),
) -> Option<Pointing> {
    let Some(manager) = &globals.pointers else {
        log::warn!("Hyprland offers no virtual pointer: touches won't reach the laptop");
        return None;
    };
    let pointer = if manager.version() >= 2 {
        manager.create_virtual_pointer_with_output(globals.seat.as_ref(), Some(output), qh, ())
    } else {
        manager.create_virtual_pointer(globals.seat.as_ref(), qh, ())
    };
    Some(Pointing {
        pointer,
        extent,
        logical: config.mode.logical_size(),
    })
}

fn render_node(device: u64) -> Option<PathBuf> {
    let entries = std::fs::read_dir(DRI).ok()?;
    let node = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| rustix::fs::stat(path).is_ok_and(|stat| stat.st_rdev == device))?;
    let is_render = node
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with(RENDER_NODE_PREFIX));
    if is_render {
        return Some(node);
    }
    let (major, minor) = (rustix::fs::major(device), rustix::fs::minor(device));
    let drm = PathBuf::from(format!("/sys/dev/char/{major}:{minor}/device/drm"));
    std::fs::read_dir(drm)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .find(|name| name.starts_with(RENDER_NODE_PREFIX))
        .map(|name| PathBuf::from(DRI).join(name))
}

fn monotonic() -> rustix::time::Timespec {
    rustix::time::clock_gettime(ClockId::Monotonic)
}

fn monotonic_us() -> u64 {
    let now = monotonic();
    let seconds = u64::try_from(now.tv_sec).unwrap_or_default();
    let nanos = u64::try_from(now.tv_nsec).unwrap_or_default();
    seconds * MICROS_PER_SECOND + nanos / NANOS_PER_MICRO
}

fn monotonic_ms() -> u32 {
    let now = monotonic();
    let seconds = u64::try_from(now.tv_sec).unwrap_or_default();
    let nanos = u64::try_from(now.tv_nsec).unwrap_or_default();
    let millis = seconds * MILLIS_PER_SECOND + nanos / NANOS_PER_MILLI;
    u32::try_from(millis & u64::from(u32::MAX)).unwrap_or_default()
}

impl<S: FrameSink> Running<'_, S> {
    fn run(&mut self) -> Result<(), StreamError> {
        loop {
            if self.parts.stop.load(Ordering::Acquire) {
                return Ok(());
            }
            self.obey();
            self.pass_on_encoded()?;
            self.follow_capture()?;
            self.ask()?;
            self.wait()?;
        }
    }

    fn obey(&mut self) {
        while let Ok(command) = self.parts.commands.try_recv() {
            let now = Instant::now();
            match command {
                Command::Ready => self.pump.ready(now),
                Command::Ack { stream, frame } => self.pump.acked(stream, frame, now),
                Command::Input(input) => {
                    if let Some(sample) = &input.pen
                        && let Some(stylus) = &mut self.stylus
                    {
                        stylus.play(sample);
                        let let_go = self.gestures.stop();
                        if let Some(pointing) = &self.pointing {
                            pointing.play(&let_go, monotonic_ms());
                        }
                        continue;
                    }
                    let acts = self.gestures.act(input, now);
                    if let Some(pointing) = &self.pointing {
                        pointing.play(&acts, monotonic_ms());
                    }
                }
            }
        }
    }

    fn pass_on_encoded(&mut self) -> Result<(), StreamError> {
        while let Some(frame) = self.encoder.take()? {
            if let Err(dropped) = self
                .pump
                .encoded(&frame, Instant::now(), |message| self.sink.send(message))
            {
                log::debug!("a display frame was dropped: {dropped:?}");
            }
        }
        Ok(())
    }

    fn follow_capture(&mut self) -> Result<(), StreamError> {
        if self.link.state.stopped {
            return Err(StreamError::Gone);
        }
        if self.link.state.constraint_rounds > 1
            && self
                .link
                .state
                .constraints
                .as_ref()
                .and_then(|constraints| constraints.size)
                != Some(self.size)
        {
            return Err(StreamError::Resized);
        }
        let Some(outcome) = self.link.state.outcome.take() else {
            return Ok(());
        };
        let Some((frame, slot)) = self.pending.take() else {
            return Ok(());
        };
        frame.destroy();
        match outcome {
            Outcome::Ready => {
                let ask = self.pump.captured(slot, Instant::now());
                self.act_on(ask)?;
            }
            Outcome::Failed(Failure::Stopped) => return Err(StreamError::Gone),
            Outcome::Failed(Failure::BufferConstraints) => return Err(StreamError::Resized),
            Outcome::Failed(Failure::Unknown) => self.pump.capture_abandoned(),
        }
        Ok(())
    }

    fn ask(&mut self) -> Result<(), StreamError> {
        while let Some(ask) = self.pump.next(Instant::now()) {
            if !self.act_on(ask)? {
                break;
            }
        }
        Ok(())
    }

    fn act_on(&mut self, ask: Ask) -> Result<bool, StreamError> {
        match ask {
            Ask::Capture => Ok(self.capture()),
            Ask::Encode { slot, keyframe } => {
                let buffer = self.slots[slot].slot.gst_buffer()?;
                self.encoder.encode(buffer, monotonic_us(), keyframe)?;
                Ok(true)
            }
        }
    }

    fn capture(&mut self) -> bool {
        let last = self.pump.last_slot();
        let free = self
            .slots
            .iter()
            .enumerate()
            .position(|(index, slot)| Some(index) != last && !slot.slot.busy());
        let Some(index) = free else {
            self.pump.capture_abandoned();
            return false;
        };
        let qh = self.link.queue.handle();
        let frame = self.session.create_frame(&qh, ());
        let (width, height) = self.size;
        frame.attach_buffer(&self.slots[index].buffer);
        frame.damage_buffer(
            0,
            0,
            i32::try_from(width).unwrap_or(i32::MAX),
            i32::try_from(height).unwrap_or(i32::MAX),
        );
        frame.capture();
        self.pending = Some((frame, index));
        true
    }

    fn wait(&mut self) -> Result<(), StreamError> {
        self.link.queue.flush().map_err(wayland_error)?;
        self.link
            .queue
            .dispatch_pending(&mut self.link.state)
            .map_err(wayland_error)?;
        let Some(guard) = self.link.queue.prepare_read() else {
            return Ok(());
        };
        let timeout = rustix::time::Timespec {
            tv_sec: 0,
            tv_nsec: i64::try_from(TICK.as_nanos()).unwrap_or_default(),
        };
        let (wayland_ready, woken) = {
            let connection_fd = guard.connection_fd();
            let mut fds = [
                PollFd::new(&connection_fd, PollFlags::IN),
                PollFd::new(&*self.parts.waker, PollFlags::IN),
            ];
            match rustix::event::poll(&mut fds, Some(&timeout)) {
                Ok(_) | Err(rustix::io::Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
            (
                fds[0].revents().contains(PollFlags::IN),
                fds[1].revents().contains(PollFlags::IN),
            )
        };
        if wayland_ready {
            match guard.read() {
                Ok(_) => {}
                Err(wayland_client::backend::WaylandError::Io(error))
                    if error.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(error) => return Err(wayland_error(error)),
            }
        } else {
            drop(guard);
        }
        if woken {
            let mut drained = [0_u8; 8];
            rustix::io::read(&*self.parts.waker, &mut drained).ok();
        }
        self.link
            .queue
            .dispatch_pending(&mut self.link.state)
            .map_err(wayland_error)?;
        Ok(())
    }
}
