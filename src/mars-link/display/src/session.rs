use std::time::Duration;
use std::time::Instant;

use mars_link_pointer::Display;
use mars_link_pointer::Rect;

use crate::mode::ENCODER_LARGEST_SIDE_PX;
use crate::mode::OutputMode;
use crate::mode::output_name;
use crate::placement;
use crate::stream::Command;
use crate::stream::Ended;
use crate::stream::StreamConfig;
use crate::stream::StreamError;
use crate::touch::Input;

pub const GRACE: Duration = Duration::from_secs(30);
pub const OPEN_LIMIT: Duration = Duration::from_mins(2);
const CLOSED_ON_THE_DEVICE: &str = "Closed on the device";
const LINK_LOST: &str = "The link to the device was lost";
const NOT_OPENED: &str = "It wasn't opened on the device";
const SCREEN_GONE: &str = "The screen went away";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ScreenError(String);

impl ScreenError {
    #[must_use]
    pub fn new(reason: String) -> Self {
        ScreenError(reason)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScreenPlan {
    pub name: String,
    pub workspace: u32,
    pub mode: OutputMode,
    pub position: (i32, i32),
}

pub trait Screens: Send + Sync {
    fn show(&self, plan: &ScreenPlan) -> impl Future<Output = Result<(), ScreenError>> + Send;
    fn change(&self, plan: &ScreenPlan) -> impl Future<Output = Result<(), ScreenError>> + Send;
    fn hide(&self, name: &str) -> impl Future<Output = Result<(), ScreenError>> + Send;
    fn others(&self, name: &str) -> impl Future<Output = Result<Vec<Rect>, ScreenError>> + Send;
}

pub trait Running: Send + Sync {
    fn tell(&self, command: Command);
}

impl Running for crate::stream::Stream {
    fn tell(&self, command: Command) {
        crate::stream::Stream::tell(self, command);
    }
}

pub trait Streams: Send + Sync {
    fn open(&self, device: &str, config: StreamConfig) -> Result<Box<dyn Running>, StreamError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Off,
    Starting,
    On,
    Paused,
}

impl State {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            State::Off => "off",
            State::Starting => "starting",
            State::On => "on",
            State::Paused => "paused",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tell {
    Start,
    Stop,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct Refused(pub String);

pub struct Kit<'a, S: Screens, T: Streams> {
    pub screens: &'a S,
    pub streams: &'a T,
}

pub struct Session {
    device: String,
    name: String,
    state: State,
    detail: String,
    display: Display,
    place: Option<Rect>,
    devices: Vec<Rect>,
    plan: Option<ScreenPlan>,
    stream: Option<(u32, Box<dyn Running>)>,
    streams_made: u32,
    shown: bool,
    since: Instant,
}

impl Session {
    #[must_use]
    pub fn new(device: &str, display: Display, place: Option<Rect>, now: Instant) -> Self {
        Session {
            device: device.to_owned(),
            name: output_name(device),
            state: State::Off,
            detail: String::new(),
            display,
            place,
            devices: Vec::new(),
            plan: None,
            stream: None,
            streams_made: 0,
            shown: false,
            since: now,
        }
    }

    #[must_use]
    pub fn state(&self) -> State {
        self.state
    }

    #[must_use]
    pub fn detail(&self) -> &str {
        &self.detail
    }

    #[must_use]
    pub fn workspace(&self) -> Option<u32> {
        self.plan.as_ref().map(|plan| plan.workspace)
    }

    #[must_use]
    pub fn output(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn output_rect(&self) -> Option<Rect> {
        if self.state == State::Off {
            return None;
        }
        let plan = self.plan.as_ref()?;
        let (width, height) = plan.mode.logical_size();
        Some(Rect {
            x: plan.position.0,
            y: plan.position.1,
            width: i32::try_from(width).unwrap_or(i32::MAX),
            height: i32::try_from(height).unwrap_or(i32::MAX),
        })
    }

    pub fn set_devices(&mut self, devices: Vec<Rect>) {
        self.devices = devices;
    }

    fn enter(&mut self, state: State, now: Instant) {
        self.state = state;
        self.since = now;
    }

    async fn plan(
        &self,
        screens: &impl Screens,
        workspace: u32,
    ) -> Result<ScreenPlan, ScreenError> {
        let mode = OutputMode::for_display(&self.display);
        if !mode.fits_the_encoder() {
            return Err(ScreenError::new(format!(
                "its {}x{} px screen is larger than the encoder takes ({ENCODER_LARGEST_SIDE_PX} px a side)",
                mode.width, mode.height
            )));
        }
        let (width, height) = mode.logical_size();
        let size = (
            i32::try_from(width).unwrap_or(i32::MAX),
            i32::try_from(height).unwrap_or(i32::MAX),
        );
        let others = screens.others(&self.name).await?;
        Ok(ScreenPlan {
            name: self.name.clone(),
            workspace,
            mode,
            position: placement::position(self.place, size, &others, &self.devices),
        })
    }

    pub async fn start(
        &mut self,
        kit: &Kit<'_, impl Screens, impl Streams>,
        workspace: u32,
        now: Instant,
    ) -> Result<Vec<Tell>, Refused> {
        if self.state != State::Off {
            return Ok(Vec::new());
        }
        let shown = match self.plan(kit.screens, workspace).await {
            Ok(plan) => kit.screens.show(&plan).await.map(|()| plan),
            Err(error) => Err(error),
        };
        match shown {
            Ok(plan) => {
                self.plan = Some(plan);
                self.detail.clear();
                self.shown = false;
                self.enter(State::Starting, now);
                Ok(vec![Tell::Start])
            }
            Err(error) => {
                kit.screens.hide(&self.name).await.ok();
                self.detail = format!("Couldn't make the screen: {error}");
                Err(Refused(self.detail.clone()))
            }
        }
    }

    pub async fn stop(
        &mut self,
        kit: &Kit<'_, impl Screens, impl Streams>,
        now: Instant,
    ) -> Vec<Tell> {
        if self.state == State::Off {
            return Vec::new();
        }
        self.off(kit, "", now).await;
        vec![Tell::Stop]
    }

    pub async fn ready(
        &mut self,
        kit: &Kit<'_, impl Screens, impl Streams>,
        now: Instant,
    ) -> Vec<Tell> {
        if !matches!(self.state, State::Starting | State::On) {
            return Vec::new();
        }
        self.shown = true;
        if let Some((_, stream)) = &self.stream {
            stream.tell(Command::Ready);
            return Vec::new();
        }
        self.open_stream(kit, now).await
    }

    async fn open_stream(
        &mut self,
        kit: &Kit<'_, impl Screens, impl Streams>,
        now: Instant,
    ) -> Vec<Tell> {
        let Some(plan) = &self.plan else {
            return Vec::new();
        };
        self.streams_made += 1;
        let config = StreamConfig {
            output: self.name.clone(),
            mode: plan.mode,
            stream: self.streams_made,
            shown: self.shown,
        };
        match kit.streams.open(&self.device, config) {
            Ok(stream) => {
                self.stream = Some((self.streams_made, stream));
                self.enter(State::On, now);
                Vec::new()
            }
            Err(error) => {
                self.off(kit, &format!("The picture couldn't start: {error}"), now)
                    .await;
                vec![Tell::Stop]
            }
        }
    }

    pub fn acked(&self, stream: u32, frame: u32) {
        if let Some((_, running)) = &self.stream {
            running.tell(Command::Ack { stream, frame });
        }
    }

    pub fn input(&self, input: Input) {
        if let Some((_, running)) = &self.stream {
            running.tell(Command::Input(input));
        }
    }

    pub async fn display_changed(
        &mut self,
        kit: &Kit<'_, impl Screens, impl Streams>,
        display: Display,
        now: Instant,
    ) -> Vec<Tell> {
        let turned = OutputMode::for_display(&display) != OutputMode::for_display(&self.display);
        self.display = display;
        if !turned {
            return Vec::new();
        }
        self.replan(kit, now).await
    }

    pub async fn placed(
        &mut self,
        kit: &Kit<'_, impl Screens, impl Streams>,
        place: Option<Rect>,
        devices: Vec<Rect>,
        now: Instant,
    ) -> Vec<Tell> {
        if place == self.place && devices == self.devices {
            return Vec::new();
        }
        self.place = place;
        self.devices = devices;
        self.replan(kit, now).await
    }

    async fn replan(
        &mut self,
        kit: &Kit<'_, impl Screens, impl Streams>,
        now: Instant,
    ) -> Vec<Tell> {
        let (Some(old), State::Starting | State::On | State::Paused) = (&self.plan, self.state)
        else {
            return Vec::new();
        };
        let workspace = old.workspace;
        let plan = match self.plan(kit.screens, workspace).await {
            Ok(plan) => plan,
            Err(error) => {
                log::warn!("{} keeps its place: {error}", self.name);
                return Vec::new();
            }
        };
        if Some(&plan) == self.plan.as_ref() {
            return Vec::new();
        }
        let resized = self.plan.as_ref().is_some_and(|old| old.mode != plan.mode);
        if resized {
            self.stream = None;
        }
        if let Err(error) = kit.screens.change(&plan).await {
            log::warn!("{} wasn't changed: {error}", self.name);
        }
        self.plan = Some(plan);
        if resized && self.state == State::On {
            return self.open_stream(kit, now).await;
        }
        Vec::new()
    }

    pub async fn hyprland_reloaded(&mut self, kit: &Kit<'_, impl Screens, impl Streams>) {
        let (Some(plan), false) = (&self.plan, self.state == State::Off) else {
            return;
        };
        if let Err(error) = kit.screens.show(plan).await {
            log::warn!("{} wasn't set up again after a reload: {error}", self.name);
        }
    }

    pub fn link_lost(&mut self, now: Instant) {
        if matches!(self.state, State::Starting | State::On) {
            self.stream = None;
            self.shown = false;
            self.enter(State::Paused, now);
        }
    }

    #[must_use]
    pub fn linked(&mut self, now: Instant) -> Vec<Tell> {
        if self.state != State::Paused {
            return Vec::new();
        }
        self.enter(State::Starting, now);
        vec![Tell::Start]
    }

    pub async fn ended_on_the_device(
        &mut self,
        kit: &Kit<'_, impl Screens, impl Streams>,
        now: Instant,
    ) {
        if self.state != State::Off {
            self.off(kit, CLOSED_ON_THE_DEVICE, now).await;
        }
    }

    pub async fn stream_ended(
        &mut self,
        kit: &Kit<'_, impl Screens, impl Streams>,
        stream: u32,
        ended: Ended,
        now: Instant,
    ) -> Vec<Tell> {
        if self
            .stream
            .as_ref()
            .is_none_or(|(current, _)| *current != stream)
        {
            return Vec::new();
        }
        self.stream = None;
        match ended {
            Ended::Stopped => Vec::new(),
            Ended::Failed(reason) if reason == StreamError::Resized.to_string() => {
                self.open_stream(kit, now).await
            }
            Ended::Failed(reason) if reason == StreamError::Gone.to_string() => {
                self.off(kit, SCREEN_GONE, now).await;
                vec![Tell::Stop]
            }
            Ended::Failed(reason) => {
                self.off(kit, &format!("The picture stopped: {reason}"), now)
                    .await;
                vec![Tell::Stop]
            }
        }
    }

    pub async fn tick(
        &mut self,
        kit: &Kit<'_, impl Screens, impl Streams>,
        now: Instant,
    ) -> Vec<Tell> {
        let waited = now.duration_since(self.since);
        match self.state {
            State::Paused if waited >= GRACE => {
                self.off(kit, LINK_LOST, now).await;
                Vec::new()
            }
            State::Starting if waited >= OPEN_LIMIT => {
                self.off(kit, NOT_OPENED, now).await;
                vec![Tell::Stop]
            }
            _ => Vec::new(),
        }
    }

    async fn off(&mut self, kit: &Kit<'_, impl Screens, impl Streams>, detail: &str, now: Instant) {
        self.stream = None;
        if let Err(error) = kit.screens.hide(&self.name).await {
            log::warn!("{} may still be there: {error}", self.name);
        }
        self.plan = None;
        self.shown = false;
        detail.clone_into(&mut self.detail);
        self.enter(State::Off, now);
    }
}
