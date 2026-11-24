use std::collections::HashSet;
use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::Duration;

use ashpd::desktop::Session;
use ashpd::desktop::input_capture::Activated;
use ashpd::desktop::input_capture::ActivatedBarrier;
use ashpd::desktop::input_capture::Barrier as PortalBarrier;
use ashpd::desktop::input_capture::BarrierID;
use ashpd::desktop::input_capture::Capabilities;
use ashpd::desktop::input_capture::ConnectToEISOptions;
use ashpd::desktop::input_capture::CreateSessionOptions;
use ashpd::desktop::input_capture::DisableOptions;
use ashpd::desktop::input_capture::EnableOptions;
use ashpd::desktop::input_capture::GetZonesOptions;
use ashpd::desktop::input_capture::InputCapture;
use ashpd::desktop::input_capture::ReleaseOptions;
use ashpd::desktop::input_capture::SetPointerBarriersOptions;
use ashpd::desktop::input_capture::Zones;
use ashpd::wire::ObjectPath;
use futures_lite::StreamExt;
use mars_link_display::hyprland::Hyprctl;
use mars_link_display::hyprland::Hyprland;
use mars_link_pointer::Event;
use mars_link_pointer::Rect;
use mars_link_pointer::Shown;
use mars_link_pointer::Side;
use mars_link_pointer::edges;
use mars_link_pointer::edges::Barrier;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::oneshot;
use tokio::time;

use crate::universal::driver::Backlog;
use crate::universal::driver::Input;
use crate::universal::driver::Targets;
use crate::universal::reader::Reader;

const PORTAL_CALL_LIMIT: Duration = Duration::from_secs(3);
const READER_READY_LIMIT: Duration = Duration::from_secs(2);
const ON_THE_LINE_PX: f64 = 2.0;
const REARM_SETTLE: Duration = Duration::from_millis(300);
const BARRIER_TRIES: usize = 2;

type Line = (i32, i32, i32, i32);

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Command {
    Arm(Targets),
    Release(Option<(f64, f64)>),
}

#[derive(Debug, thiserror::Error)]
enum CaptureError {
    #[error("{0}")]
    Portal(#[from] ashpd::Error),
    #[error("the portal did not answer in time")]
    Slow,
    #[error("the input reader did not start: {0}")]
    Reader(String),
    #[error("the compositor refused every barrier")]
    NoBarrier,
    #[error("Hyprland's screens: {0}")]
    Screens(String),
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Activations {
    current: Option<u32>,
    newest: Option<u32>,
    ended_up_to: Option<u32>,
}

impl Activations {
    fn activated(&mut self, id: Option<u32>) -> bool {
        if let Some(id) = id {
            let stale = self.newest.is_some_and(|newest| id <= newest)
                || self.ended_up_to.is_some_and(|ended| id <= ended);
            if stale {
                return false;
            }
            self.newest = Some(id);
        }
        self.current = Some(id.unwrap_or_default());
        true
    }

    fn deactivated(&mut self, id: Option<u32>) -> bool {
        let Some(id) = id else {
            return self.current.take().is_some();
        };
        self.ended_up_to = Some(self.ended_up_to.map_or(id, |ended| ended.max(id)));
        if self.current.is_some_and(|current| current <= id) {
            self.current = None;
            return true;
        }
        false
    }

    fn disabled(&mut self) -> bool {
        self.current.take().is_some()
    }

    fn captured(&self) -> bool {
        self.current.is_some()
    }

    fn release_id(&self) -> (u32, bool) {
        match self.current {
            Some(id) => (id, true),
            None => (self.newest.unwrap_or_default(), false),
        }
    }
}

#[derive(Debug, Default)]
struct Rearm(Option<time::Instant>);

impl Rearm {
    fn after_change(&mut self, now: time::Instant) {
        self.0 = Some(now + REARM_SETTLE);
    }

    fn waiting(&self) -> bool {
        self.0.is_some()
    }

    fn deadline(&self) -> time::Instant {
        self.0.unwrap_or_else(time::Instant::now)
    }

    fn clear(&mut self) {
        self.0 = None;
    }
}

fn keep_valid(barriers: Vec<Barrier>, screens: &[Rect]) -> (Vec<Barrier>, Vec<Barrier>) {
    barriers
        .into_iter()
        .partition(|barrier| edges::valid_for_hyprland(screens, barrier.edge.portal_line()))
}

fn ask_again(tries: usize, outcome: &Result<bool, CaptureError>) -> bool {
    tries < BARRIER_TRIES && matches!(outcome, Err(CaptureError::NoBarrier))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    Idle,
    Stop,
}

async fn call<T, E: Into<CaptureError>>(
    future: impl Future<Output = Result<T, E>>,
) -> Result<T, CaptureError> {
    time::timeout(PORTAL_CALL_LIMIT, future)
        .await
        .map_err(|_| CaptureError::Slow)?
        .map_err(Into::into)
}

pub(crate) async fn run(
    mut commands: UnboundedReceiver<Command>,
    inputs: mpsc::Sender<Input>,
    backlog: Backlog,
) {
    let mut sessions = 0;
    loop {
        let targets = loop {
            match commands.recv().await {
                Some(Command::Arm(targets)) if !targets.is_empty() => break targets,
                Some(Command::Arm(_) | Command::Release(_)) => {}
                None => return,
            }
        };
        sessions += 1;
        let flow = match call(InputCapture::new()).await {
            Ok(capture) => {
                let to = Driving {
                    inputs: &inputs,
                    backlog: &backlog,
                };
                serve(&capture, sessions, targets, &mut commands, to).await
            }
            Err(error) => Err(error),
        };
        match flow {
            Ok(Flow::Idle) => {}
            Ok(Flow::Stop) => return,
            Err(error) => {
                log::warn!("pointer capture failed: {error}");
                inputs.send(Input::CaptureFailed).ok();
            }
        }
    }
}

struct Driving<'a> {
    inputs: &'a mpsc::Sender<Input>,
    backlog: &'a Backlog,
}

async fn serve(
    capture: &InputCapture,
    number: u64,
    targets: Targets,
    commands: &mut UnboundedReceiver<Command>,
    to: Driving<'_>,
) -> Result<Flow, CaptureError> {
    log::debug!("InputCapture portal version {}", capture.version());
    let options = CreateSessionOptions::default()
        .set_capabilities(Capabilities::KEYBOARD | Capabilities::POINTER);
    let (session, granted) = call(capture.create_session(None, options)).await?;
    let mut open = Open {
        session,
        number,
        inputs: to.inputs.clone(),
        backlog: to.backlog.clone(),
        stop_reader: Arc::new(AtomicBool::new(false)),
        barriers: Vec::new(),
        told_blocked: HashSet::new(),
        told_invalid: HashSet::new(),
        wanted: targets,
        activations: Activations::default(),
        rearm: Rearm::default(),
        enabled: false,
        pending: false,
    };
    let flow = open.serve(capture, granted, commands).await;
    open.close().await;
    flow
}

struct Open {
    session: Session<InputCapture>,
    number: u64,
    inputs: mpsc::Sender<Input>,
    backlog: Backlog,
    stop_reader: Arc<AtomicBool>,
    barriers: Vec<Barrier>,
    told_blocked: HashSet<(String, Side)>,
    told_invalid: HashSet<Line>,
    wanted: Targets,
    activations: Activations,
    rearm: Rearm,
    enabled: bool,
    pending: bool,
}

impl Open {
    async fn serve(
        &mut self,
        capture: &InputCapture,
        granted: Capabilities,
        commands: &mut UnboundedReceiver<Command>,
    ) -> Result<Flow, CaptureError> {
        if !granted.contains(Capabilities::POINTER | Capabilities::KEYBOARD) {
            log::warn!("the portal granted only {granted:?}");
        }
        self.start_reader(capture).await?;
        let mut activated = pin!(call(capture.receive_activated()).await?);
        let mut deactivated = pin!(call(capture.receive_deactivated()).await?);
        let mut disabled = pin!(call(capture.receive_disabled()).await?);
        let mut zones_changed = pin!(call(capture.receive_zones_changed()).await?);
        self.apply(capture).await?;
        loop {
            tokio::select! {
                command = commands.recv() => match command {
                    Some(Command::Arm(targets)) if targets.is_empty() => return Ok(Flow::Idle),
                    Some(Command::Arm(targets)) => {
                        self.wanted = targets;
                        self.apply_when_free(capture).await?;
                    }
                    Some(Command::Release(cursor)) => self.release(capture, cursor).await?,
                    None => {
                        self.release(capture, None).await.ok();
                        return Ok(Flow::Stop);
                    }
                },
                Some(signal) = activated.next() => {
                    if self.ours(&signal.session_handle()) {
                        self.activated(capture, &signal).await?;
                    }
                },
                Some(signal) = deactivated.next() => {
                    if self.ours(&signal.session_handle()) {
                        self.deactivated(capture, signal.activation_id()).await?;
                    }
                },
                Some(signal) = disabled.next() => {
                    if self.ours(&signal.session_handle()) {
                        self.disabled();
                    }
                },
                Some(signal) = zones_changed.next() => {
                    if self.ours(&signal.session_handle()) {
                        self.rearm.after_change(time::Instant::now());
                    }
                },
                () = time::sleep_until(self.rearm.deadline()), if self.rearm.waiting() => {
                    self.rearm.clear();
                    self.apply_when_free(capture).await?;
                },
            }
        }
    }

    fn ours(&self, handle: &ObjectPath<'_>) -> bool {
        let ours = format!("{:?}", self.session) == format!("Session({:?})", handle.as_str());
        if !ours {
            log::debug!("a capture signal for {handle}, not {:?}", self.session);
        }
        ours
    }

    async fn start_reader(&mut self, capture: &InputCapture) -> Result<(), CaptureError> {
        let eis =
            call(capture.connect_to_eis(&self.session, ConnectToEISOptions::default())).await?;
        let (ready, on_ready) = oneshot::channel();
        Reader {
            session: self.number,
            inputs: self.inputs.clone(),
            backlog: self.backlog.clone(),
            ready,
            stop: Arc::clone(&self.stop_reader),
        }
        .spawn(eis)
        .map_err(|error| CaptureError::Reader(error.to_string()))?;
        match time::timeout(READER_READY_LIMIT, on_ready).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(_)) => Err(CaptureError::Reader("it ended".into())),
            Err(_) => Err(CaptureError::Reader("no seat in time".into())),
        }
    }

    async fn apply_when_free(&mut self, capture: &InputCapture) -> Result<(), CaptureError> {
        if self.rearm.waiting() {
            return Ok(());
        }
        if self.activations.captured() {
            self.pending = true;
            Ok(())
        } else {
            self.apply(capture).await
        }
    }

    async fn apply(&mut self, capture: &InputCapture) -> Result<(), CaptureError> {
        self.pending = false;
        if self.enabled {
            call(capture.disable(&self.session, DisableOptions::default())).await?;
            self.enabled = false;
            self.inputs.send(Input::Armed(None)).ok();
        }
        let mut tries = 0;
        let armed = loop {
            tries += 1;
            let outcome = self.arm(capture).await;
            if !ask_again(tries, &outcome) {
                break outcome?;
            }
            log::info!("every barrier was refused; asking for the screens again");
        };
        if !armed {
            return Ok(());
        }
        call(capture.enable(&self.session, EnableOptions::default())).await?;
        self.enabled = true;
        for barrier in &self.barriers {
            log::info!(
                "pointer barrier {:?} armed for {}",
                barrier.edge.portal_line(),
                barrier.devices().collect::<Vec<_>>().join(", ")
            );
        }
        self.inputs.send(Input::Armed(Some(self.number))).ok();
        Ok(())
    }

    async fn arm(&mut self, capture: &InputCapture) -> Result<bool, CaptureError> {
        let zones = call(async {
            capture
                .zones(&self.session, GetZonesOptions::default())
                .await?
                .response()
        })
        .await?;
        let screens = Hyprland::new(Hyprctl)
            .screens()
            .await
            .map_err(|error| CaptureError::Screens(error.to_string()))?;
        let zone_rects = screens_of(&zones);
        self.inputs
            .send(Input::Pointer(Event::Screens {
                screens: zone_rects.clone(),
            }))
            .ok();
        let shown: Vec<Shown> = self.wanted.shown.iter().map(|(_, shown)| *shown).collect();
        let plan = edges::barriers(
            &zone_rects,
            self.wanted
                .places
                .iter()
                .map(|(device, place)| (device.as_str(), *place)),
            &shown,
        );
        for blocked in plan.blocked {
            if self
                .told_blocked
                .insert((blocked.device.clone(), blocked.side))
            {
                log::info!(
                    "no barrier for {} on the {:?} side of the screen at {:?}: another screen touches that side",
                    blocked.device,
                    blocked.side,
                    blocked.screen
                );
            }
        }
        let (valid, invalid) = keep_valid(plan.barriers, &screens);
        for barrier in invalid {
            if self.told_invalid.insert(barrier.edge.portal_line()) {
                log::warn!(
                    "no barrier {:?} for {}: Hyprland would refuse it against its screens {screens:?}",
                    barrier.edge.portal_line(),
                    barrier.devices().collect::<Vec<_>>().join(", ")
                );
            }
        }
        self.barriers = valid;
        if self.barriers.is_empty() {
            log::info!("no placed device touches a screen; nothing armed");
            return Ok(false);
        }
        self.ask_barriers(capture, zones.zone_set()).await?;
        Ok(true)
    }

    async fn ask_barriers(
        &mut self,
        capture: &InputCapture,
        zone_set: u32,
    ) -> Result<(), CaptureError> {
        let asked: Vec<PortalBarrier> = self
            .barriers
            .iter()
            .filter_map(|barrier| {
                Some(PortalBarrier::new(
                    BarrierID::new(barrier.id)?,
                    barrier.edge.portal_line(),
                ))
            })
            .collect();
        let answer = call(async {
            capture
                .set_pointer_barriers(
                    &self.session,
                    &asked,
                    zone_set,
                    SetPointerBarriersOptions::default(),
                )
                .await?
                .response()
        })
        .await?;
        let refused: Vec<u32> = answer.failed_barriers().iter().map(|id| id.get()).collect();
        self.barriers.retain(|barrier| {
            let keep = !refused.contains(&barrier.id);
            if !keep {
                log::warn!(
                    "the compositor refused the barrier {:?} for {}",
                    barrier.edge.portal_line(),
                    barrier.devices().collect::<Vec<_>>().join(", ")
                );
            }
            keep
        });
        if self.barriers.is_empty() {
            return Err(CaptureError::NoBarrier);
        }
        Ok(())
    }

    async fn activated(
        &mut self,
        capture: &InputCapture,
        signal: &Activated,
    ) -> Result<(), CaptureError> {
        if !self.activations.activated(signal.activation_id()) {
            log::debug!("a stale activation {:?} ignored", signal.activation_id());
            return Ok(());
        }
        let cursor = signal
            .cursor_position()
            .map(|(x, y)| (f64::from(x), f64::from(y)));
        let id = match signal.barrier_id() {
            Some(ActivatedBarrier::Barrier(id)) => Some(id.get()),
            Some(ActivatedBarrier::UnknownBarrier) | None => None,
        };
        let crossed = barrier_for(&self.barriers, id, cursor);
        let entry = crossed
            .zip(cursor)
            .and_then(|(barrier, cursor)| barrier.entry(cursor));
        if let Some((stretch, cursor)) = entry {
            self.inputs
                .send(Input::Pointer(Event::Entered {
                    device: stretch.device.clone(),
                    edge: stretch.edge,
                    cursor,
                }))
                .ok();
            return Ok(());
        }
        log::warn!("captured at no known barrier ({id:?}); releasing");
        self.release(capture, None).await
    }

    async fn deactivated(
        &mut self,
        capture: &InputCapture,
        id: Option<u32>,
    ) -> Result<(), CaptureError> {
        if !self.activations.deactivated(id) {
            return Ok(());
        }
        self.inputs.send(Input::Pointer(Event::Deactivated)).ok();
        if self.pending && !self.rearm.waiting() {
            self.apply(capture).await?;
        }
        Ok(())
    }

    fn disabled(&mut self) {
        log::info!("the compositor disabled pointer capture; arming again");
        self.enabled = false;
        if self.activations.disabled() {
            self.inputs.send(Input::Pointer(Event::Deactivated)).ok();
        }
        self.rearm.after_change(time::Instant::now());
    }

    async fn release(
        &mut self,
        capture: &InputCapture,
        cursor: Option<(f64, f64)>,
    ) -> Result<(), CaptureError> {
        let (activation, current) = self.activations.release_id();
        let cursor = cursor.filter(|_| current);
        if !current {
            log::debug!("releasing with no activation current (as {activation})");
        }
        let options = ReleaseOptions::default()
            .set_activation_id(activation)
            .set_cursor_position(cursor);
        call(capture.release(&self.session, options)).await?;
        if let Some((x, y)) = cursor {
            tokio::spawn(async move {
                if let Err(error) = Hyprland::new(Hyprctl).cursor_to(x, y).await {
                    log::warn!("the pointer could not be put back inside the screen: {error}");
                }
            });
        }
        if current
            && self.activations.deactivated(Some(activation))
            && self.pending
            && !self.rearm.waiting()
        {
            self.apply(capture).await?;
        }
        Ok(())
    }

    async fn close(&mut self) {
        self.stop_reader.store(true, Ordering::Relaxed);
        if let Err(error) = call(self.session.close()).await {
            log::debug!("closing the capture session: {error}");
        }
        self.inputs.send(Input::Armed(None)).ok();
    }
}

fn screens_of(zones: &Zones) -> Vec<Rect> {
    zones
        .regions()
        .iter()
        .map(|region| Rect {
            x: region.x_offset(),
            y: region.y_offset(),
            width: i32::try_from(region.width()).unwrap_or(i32::MAX),
            height: i32::try_from(region.height()).unwrap_or(i32::MAX),
        })
        .collect()
}

fn barrier_for(
    barriers: &[Barrier],
    id: Option<u32>,
    cursor: Option<(f64, f64)>,
) -> Option<&Barrier> {
    if let Some(id) = id {
        return barriers.iter().find(|barrier| barrier.id == id);
    }
    let on_line = |barrier: &&Barrier| {
        cursor.is_some_and(|(x, y)| {
            let edge = barrier.edge;
            let (across, along) = if edge.side.is_horizontal() {
                (x, y)
            } else {
                (y, x)
            };
            (across - f64::from(edge.laptop_side())).abs() <= ON_THE_LINE_PX
                && along >= f64::from(edge.from) - ON_THE_LINE_PX
                && along <= f64::from(edge.to) + ON_THE_LINE_PX
        })
    };
    match barriers {
        [only] => Some(only),
        _ => barriers.iter().find(on_line),
    }
}

#[cfg(test)]
mod tests {
    use mars_link_pointer::Edge;
    use mars_link_pointer::edges::Stretch;

    use super::*;

    fn barrier(id: u32, side: Side, across: i32) -> Barrier {
        let edge = Edge {
            side,
            across,
            from: 0,
            to: 1124,
        };
        Barrier {
            id,
            edge,
            stretches: vec![Stretch {
                device: format!("device {id}"),
                edge,
            }],
        }
    }

    #[test]
    fn a_stale_deactivation_never_ends_a_newer_activation() {
        let mut activations = Activations::default();
        assert!(activations.activated(Some(5)));
        assert!(activations.deactivated(Some(5)));
        assert!(activations.activated(Some(10)));
        assert!(!activations.deactivated(Some(5)));
        assert!(activations.captured());
        assert_eq!(activations.release_id(), (10, true));
        assert!(activations.deactivated(Some(10)));
        assert_eq!(activations.release_id(), (10, false));
    }

    #[test]
    fn an_activation_already_ended_or_older_is_ignored() {
        let mut activations = Activations::default();
        assert!(activations.activated(Some(10)));
        assert!(!activations.activated(Some(5)));
        assert_eq!(activations.release_id(), (10, true));
        assert!(activations.deactivated(Some(15)));
        assert!(!activations.activated(Some(15)));
        assert!(!activations.captured());
        assert!(activations.activated(Some(20)));
        assert!(activations.disabled());
        assert!(!activations.captured());
    }

    #[test]
    fn our_release_ends_the_activation_without_a_deactivated_signal() {
        let mut activations = Activations::default();
        assert!(activations.activated(Some(15)));
        let (released, current) = activations.release_id();
        assert!(current);
        assert!(activations.deactivated(Some(released)));
        assert!(!activations.captured());
        assert!(!activations.deactivated(Some(15)));
        assert!(!activations.activated(Some(15)));
        assert!(activations.activated(Some(20)));
    }

    #[test]
    fn a_release_with_nothing_activated_still_names_an_id() {
        let activations = Activations::default();
        assert_eq!(activations.release_id(), (0, false));
        let mut unnamed = Activations::default();
        assert!(unnamed.activated(None));
        assert!(unnamed.deactivated(Some(5)));
        assert!(!unnamed.captured());
    }

    #[test]
    fn rearming_waits_for_the_screens_to_settle() {
        let mut rearm = Rearm::default();
        assert!(!rearm.waiting());
        let start = time::Instant::now();
        rearm.after_change(start);
        assert_eq!(rearm.deadline(), start + REARM_SETTLE);
        rearm.after_change(start + REARM_SETTLE / 2);
        assert!(rearm.waiting());
        assert_eq!(rearm.deadline(), start + REARM_SETTLE / 2 + REARM_SETTLE);
        rearm.clear();
        assert!(!rearm.waiting());
    }

    #[test]
    fn a_barrier_hyprland_would_refuse_is_skipped() {
        let left = barrier(1, Side::Left, 0);
        let stale = Barrier {
            id: 2,
            edge: Edge {
                side: Side::Right,
                across: 1800,
                from: 0,
                to: 1124,
            },
            ..barrier(2, Side::Right, 1800)
        };
        let screens = [Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1125,
        }];
        let (kept, skipped) = keep_valid(vec![left.clone(), stale.clone()], &screens);
        assert_eq!(kept, vec![left]);
        assert_eq!(skipped, vec![stale]);
    }

    #[test]
    fn every_barrier_refused_asks_again_once() {
        let refused = Err(CaptureError::NoBarrier);
        assert!(ask_again(1, &refused));
        assert!(!ask_again(2, &refused));
        assert!(!ask_again(1, &Err(CaptureError::Slow)));
        assert!(!ask_again(1, &Ok(true)));
    }

    #[test]
    fn the_crossed_barrier_is_found_by_id_then_by_where_the_cursor_is() {
        let barriers = [barrier(1, Side::Right, 1800), barrier(2, Side::Left, 0)];
        assert_eq!(barrier_for(&barriers, Some(2), None), Some(&barriers[1]));
        assert_eq!(barrier_for(&barriers, Some(9), Some((1799.0, 5.0))), None);
        assert_eq!(
            barrier_for(&barriers, None, Some((1799.0, 500.0))),
            Some(&barriers[0])
        );
        assert_eq!(
            barrier_for(&barriers, None, Some((0.0, 500.0))),
            Some(&barriers[1])
        );
        assert_eq!(barrier_for(&barriers, None, Some((900.0, 500.0))), None);
        assert_eq!(barrier_for(&barriers, None, None), None);
        assert_eq!(barrier_for(&barriers[..1], None, None), Some(&barriers[0]));
    }
}
