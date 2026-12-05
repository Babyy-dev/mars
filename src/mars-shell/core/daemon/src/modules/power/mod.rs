mod apply;
mod awake;
mod boost;
mod daemon;
#[cfg(test)]
mod goldens;
mod info;
mod profile;
mod sleep_culprit;
mod sys;
mod view;
mod watch;

use std::future;
use std::io;
use std::mem;
use std::sync::Arc;
use std::time::Duration;

use jiff::tz::TimeZone;
use mars_core_proto::Kind;
use serde_json::{Map, Value, json};
use tokio::time::Instant;

use crate::hub::Hub;
use crate::mailbox::{Cmd, CmdError};
use crate::module::{BoxFuture, Ctx, Module};
use crate::modules::idle;
use crate::util::charge::Levels;
use crate::util::py;
use crate::util::state_file_watch::StateFileWatch;
use crate::util::uevent::Uevents;
use crate::util::{mono, now_s, now_whole_s, sleep_until};
use apply::ApplyError;
use awake::{Awake, Ends};
use daemon::{Background, Effects};
use info::{Eta, FIRMWARE_SWITCHES, Info, Limit, ReadTime};
use sys::{SwitchState, Sys};
use view::EnergySample;
use watch::{PerformanceFlag, Woke};

const PANEL: &str = "power";
const BAR_READ_EVERY: Duration = Duration::from_secs(30);
const REREAD_AFTER_PLUG: Duration = Duration::from_secs(5);
const PANEL_READ_EVERY: Duration = Duration::from_secs(2);
const PANEL_FIRST_WATTS_AFTER: Duration = Duration::from_millis(700);
const HISTORY_REREAD_EVERY: Duration = Duration::from_mins(1);
const POWER_BURST_SETTLE: Duration = Duration::from_millis(200);
const POWER_SUPPLY_EVENT: &[u8] = b"SUBSYSTEM=power_supply";
const GAME_MODE_TOPIC: &str = "gamemode";

pub(super) struct Power;

impl Module for Power {
    fn id(&self) -> &'static str {
        "power"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![
            ("power.battery".into(), Kind::State),
            ("power.mode".into(), Kind::State),
            ("power.limit".into(), Kind::State),
            ("power.firmware".into(), Kind::List),
            ("power.details".into(), Kind::State),
            ("power.cpu".into(), Kind::State),
            ("power.awake".into(), Kind::State),
        ]
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move { Watcher::new(ctx).run().await })
    }
}

#[derive(Clone, Default)]
struct ModeContext {
    ac: bool,
    state: Map<String, Value>,
    choices: Vec<String>,
    writable: bool,
}

struct Reading {
    context: ModeContext,
    info: Option<Info>,
    profile: String,
    limit: Limit,
    limit_supported: bool,
    switches: Vec<SwitchState>,
    mode_label: &'static str,
    details: Option<bool>,
    panel: Option<PanelReading>,
}

fn details_open(state: &Map<String, Value>, own: Option<bool>) -> bool {
    own.unwrap_or_else(|| state.get("details_open").is_some_and(py::truthy))
}

struct PanelReading {
    temp: Option<f64>,
    energy: Option<EnergySample>,
    details: Option<PanelDetails>,
}

struct PanelDetails {
    charger: Option<String>,
    health_trend: Option<String>,
    history_if_due: Option<Vec<Value>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reader {
    Bar,
    Panel,
}

#[derive(Clone, Copy)]
struct Want {
    panel: bool,
    history: bool,
    details: Option<bool>,
}

fn read_all(sys: &Sys, eta: &mut Eta, want: Want, tz: &TimeZone, at: ReadTime) -> Reading {
    let energy = want
        .panel
        .then(|| sys.package_energy())
        .flatten()
        .map(|reading| EnergySample {
            at: at.mono,
            counters: reading.counters,
        });
    let state = sys.load_state();
    let info = info::battery_info(sys, eta, at);
    let profile = sys.profile();
    let mut r = Reading {
        limit: sys.saved_limit(&state),
        limit_supported: sys.limit_path().is_some(),
        switches: sys.firmware_switches(),
        mode_label: info::mode(&profile).map_or("", |m| m.label),
        details: want.details,
        profile,
        info,
        context: ModeContext {
            ac: sys.on_ac(),
            choices: sys.profile_choices(),
            writable: sys.profile_writable(),
            state,
        },
        panel: None,
    };
    if want.panel {
        let open = details_open(&r.context.state, want.details);
        let details =
            (open && r.info.is_some()).then(|| read_details(sys, want, tz, r.context.ac, at.wall));
        r.panel = Some(PanelReading {
            temp: sys.cpu_temp(),
            energy,
            details,
        });
    }
    r
}

fn read_details(sys: &Sys, want: Want, tz: &TimeZone, ac: bool, wall: f64) -> PanelDetails {
    let today = view::today(wall, tz);
    PanelDetails {
        charger: if ac {
            sys.charger().map(|c| c.label)
        } else {
            None
        },
        health_trend: view::health_trend(&sys.load_jsonl("power-health.jsonl"), today),
        history_if_due: want
            .history
            .then(|| sys.load_history(info::HISTORY_SPAN, wall)),
    }
}

#[derive(Default)]
struct PanelMemory {
    cpu_last: Option<EnergySample>,
    history: Vec<Value>,
    history_at: Option<f64>,
}

impl PanelMemory {
    fn history_due(&self, t: f64) -> bool {
        self.history_at
            .is_none_or(|at| t - at > HISTORY_REREAD_EVERY.as_secs_f64())
    }
}

struct Rendered {
    states: Vec<(&'static str, Value)>,
    firmware: Vec<Value>,
    details_closed: bool,
}

fn render(
    r: Reading,
    mem: &mut PanelMemory,
    tz: &TimeZone,
    at: ReadTime,
    levels: Levels,
) -> Rendered {
    let context = &r.context;
    let once = context.state.get("full_once").is_some_and(py::truthy);
    let mut states = vec![
        (
            "power.battery",
            view::battery(r.info.as_ref(), context.ac, r.mode_label, levels.warn_at),
        ),
        (
            "power.mode",
            view::mode(
                &context.choices,
                &r.profile,
                context.ac,
                &context.state,
                context.writable,
            ),
        ),
        ("power.limit", view::limit(r.limit_supported, r.limit, once)),
    ];
    let mut details_closed = false;
    if let Some(panel) = r.panel {
        let modes_section_shown = !context.choices.is_empty();
        if modes_section_shown {
            states.push((
                "power.cpu",
                json!({"text": view::cpu_line(panel.energy, panel.temp, &mut mem.cpu_last)}),
            ));
        }
        match (panel.details, &r.info) {
            (Some(details), Some(info)) => {
                if let Some(history) = details.history_if_due {
                    mem.history = history;
                    mem.history_at = Some(at.mono);
                }
                states.push((
                    "power.details",
                    json!({
                        "open": true,
                        "history": mem.history,
                        "charger": details.charger,
                        "last_sleep": view::sleep_text(context.state.get("last_sleep"), at.wall, tz),
                        "capacity": view::capacity_text(info, details.health_trend.as_deref()),
                    }),
                ));
            }
            _ => details_closed = !details_open(&context.state, r.details),
        }
    }
    Rendered {
        states,
        firmware: view::firmware(&r.switches),
        details_closed,
    }
}

struct Watcher {
    ctx: Ctx,
    sys: Arc<Sys>,
    eta: Eta,
    tz: TimeZone,
    shown: bool,
    mem: PanelMemory,
    last_mode_context: ModeContext,
    details: Option<bool>,
    awake: Awake,
    levels: Levels,
}

impl Watcher {
    fn new(ctx: Ctx) -> Watcher {
        let sys = Arc::new(Sys::from_env(ctx.opts.dir.clone()));
        Watcher {
            ctx,
            sys,
            eta: Eta::default(),
            tz: TimeZone::try_system().unwrap_or(TimeZone::UTC),
            shown: false,
            mem: PanelMemory::default(),
            last_mode_context: ModeContext::default(),
            details: None,
            awake: Awake::off(),
            levels: Levels::default(),
        }
    }

    async fn run(mut self) -> anyhow::Result<()> {
        let uevents = open_uevents();
        let mut profile = self.mode_watch();
        let mut shown_rx = self.ctx.shown();
        self.shown = shown_rx.borrow().contains(PANEL);
        let mut chosen_levels = idle::ChosenLevel::follow(&self.ctx, |levels| levels).await;
        self.levels = chosen_levels.now();
        self.first_read().await;
        self.restore_awake().await;
        let mut game_mode = self.ctx.hub.follow(&[GAME_MODE_TOPIC]);
        let mut background = self.start_background().await?;
        let mut sleep_log = self.sleep_log_watch();
        let mut next = Some(Instant::now() + BAR_READ_EVERY);
        let mut panel_at = self.shown.then(|| Instant::now() + PANEL_FIRST_WATTS_AFTER);
        loop {
            tokio::select! {
                biased;
                changed = shown_rx.changed() => {
                    changed?;
                    let shown = shown_rx.borrow().contains(PANEL);
                    if shown != self.shown {
                        panel_at = self.panel_shown(shown).await;
                    }
                }
                r = power_event(uevents.as_ref()) => {
                    r?;
                    let woke = Woke { power_supply_event: true, ..Woke::default() };
                    background.turn(woke).await?;
                    self.read(Reader::Bar).await;
                    next = Some(Instant::now() + REREAD_AFTER_PLUG);
                }
                () = tokio::time::sleep_until(background.due()) => {
                    background.turn(Woke::default()).await?;
                }
                event = background.boost_event() => background.boosted(event).await,
                () = sleep_until(next) => {
                    self.read(Reader::Bar).await;
                    next = Some(Instant::now() + BAR_READ_EVERY);
                }
                () = sleep_until(panel_at) => {
                    self.read(Reader::Panel).await;
                    panel_at = self.shown.then(|| Instant::now() + PANEL_READ_EVERY);
                }
                r = profile_changed(profile.as_mut()) => {
                    r?;
                    let woke = Woke { profile_notified: true, ..Woke::default() };
                    background.turn(woke).await?;
                    self.publish_mode().await;
                }
                () = sleep_logged(&mut sleep_log) => {
                    let woke = Woke { sleep_logged: true, ..Woke::default() };
                    background.turn(woke).await?;
                }
                () = sleep_until(self.awake.next_check(now_whole_s())) => self.end_awake_if_due().await,
                _ = game_mode.changed_topics() => self.follow_game_mode(&mut background).await?,
                Some(levels) = chosen_levels.changed() => self.follow_levels(&mut background, levels).await,
                cmd = self.ctx.cmd() => self.command(cmd).await,
            }
        }
    }

    fn mode_watch(&self) -> Option<profile::ProfileWatch> {
        self.sys
            .mode_watch()
            .map_err(|e| log::info!("power mode: {e}"))
            .ok()
            .flatten()
    }

    fn sleep_log_watch(&self) -> Option<StateFileWatch> {
        StateFileWatch::new(self.sys.path(sys::SLEEP_LOG_FOLDER), sys::SLEEP_LOG_FILE)
            .map_err(|e| log::warn!("power: the sleep log's watch: {e}"))
            .ok()
    }

    async fn start_background(&self) -> anyhow::Result<Background> {
        let effects = self
            .ctx
            .acting()
            .map_or(Effects::LogOnly, |()| Effects::Act(self.ctx.hub.clone()));
        let performance = performance_flag(&self.ctx.hub);
        Background::start(
            Arc::clone(&self.sys),
            effects,
            performance,
            self.levels,
            self.ctx.shown(),
        )
        .await
    }

    async fn follow_levels(&mut self, background: &mut Background, levels: Levels) {
        self.levels = levels;
        background.follow_levels(levels);
        self.read(Reader::Bar).await;
    }

    async fn follow_game_mode(&self, background: &mut Background) -> anyhow::Result<()> {
        let flag = performance_flag(&self.ctx.hub);
        background.follow_performance_flag(flag).await
    }

    async fn first_read(&mut self) {
        self.ctx.state("power.cpu", json!({"text": ""}));
        self.ctx.state("power.details", json!({"open": false}));
        let reader = if self.shown {
            Reader::Panel
        } else {
            Reader::Bar
        };
        self.read(reader).await;
    }

    async fn panel_shown(&mut self, shown: bool) -> Option<Instant> {
        self.shown = shown;
        if !shown {
            self.mem.history.clear();
            self.mem.history_at = None;
            return None;
        }
        self.mem.cpu_last = None;
        self.read(Reader::Panel).await;
        Some(Instant::now() + PANEL_FIRST_WATTS_AFTER)
    }

    async fn read(&mut self, reader: Reader) {
        let want = Want {
            panel: reader == Reader::Panel && self.shown,
            history: self.mem.history_due(mono()),
            details: self.details,
        };
        let (sys, mut eta, tz) = (
            Arc::clone(&self.sys),
            mem::take(&mut self.eta),
            self.tz.clone(),
        );
        let Ok((reading, at, eta)) = tokio::task::spawn_blocking(move || {
            let at = ReadTime {
                mono: mono(),
                wall: now_s(),
            };
            (read_all(&sys, &mut eta, want, &tz, at), at, eta)
        })
        .await
        else {
            return;
        };
        self.eta = eta;
        self.last_mode_context.clone_from(&reading.context);
        let out = render(reading, &mut self.mem, &self.tz, at, self.levels);
        for (topic, value) in out.states {
            self.ctx.state(topic, value);
        }
        self.ctx.list("power.firmware", out.firmware);
        if out.details_closed {
            self.ctx
                .hub
                .merge_state("power.details", &json!({"open": false}));
        }
    }

    async fn publish_mode(&self) {
        let sys = Arc::clone(&self.sys);
        let Ok(current) = tokio::task::spawn_blocking(move || sys.profile()).await else {
            return;
        };
        let context = &self.last_mode_context;
        self.ctx.state(
            "power.mode",
            view::mode(
                &context.choices,
                &current,
                context.ac,
                &context.state,
                context.writable,
            ),
        );
    }

    async fn command(&mut self, cmd: Cmd) {
        let a = &cmd.args;
        let r = match cmd.verb.as_str() {
            "power.mode" => match a.get("name").and_then(Value::as_str) {
                Some(n) if info::mode(n).is_some() => {
                    let profile = n.to_string();
                    self.apply(move |sys| sys.set_profile(&profile)).await
                }
                _ => Err(CmdError::bad_request(
                    "name: one of low-power, quiet, balanced, performance".into(),
                )),
            },
            "power.limit" => match a.get("value").and_then(Value::as_i64) {
                Some(v) if (info::LIMIT_MIN..=100).contains(&v) && v % info::LIMIT_STEP == 0 => {
                    self.apply(move |sys| sys.set_limit(v)).await
                }
                _ => Err(CmdError::bad_request(
                    "value: 50 to 100, in steps of 5".into(),
                )),
            },
            "power.full_once" => match a.get("on").and_then(Value::as_bool) {
                Some(on) => self.apply(move |sys| sys.set_full_once(on)).await,
                None => Err(CmdError::bad_request("on: true or false".into())),
            },
            "power.firmware" => match (
                a.get("id").and_then(Value::as_str),
                a.get("on").and_then(Value::as_bool),
            ) {
                (Some(id), Some(on)) => match FIRMWARE_SWITCHES.iter().find(|s| s.id == id) {
                    Some(switch) => {
                        let switch = *switch;
                        self.apply(move |sys| sys.set_firmware_switch(&switch, on))
                            .await
                    }
                    None => Err(firmware_usage()),
                },
                _ => Err(firmware_usage()),
            },
            "power.details_open" => match a.get("on").and_then(Value::as_bool) {
                Some(on) => self.details_open(on).await,
                None => Err(CmdError::bad_request("on: true or false".into())),
            },
            "power.awake" => self.stay_awake(a).await,
            "power.cpu_now" => {
                let sys = Arc::clone(&self.sys);
                match tokio::task::spawn_blocking(move || (sys.load(), sys.cpu_temp())).await {
                    Ok((load, temp)) => {
                        let load = load.unwrap_or(0.0);
                        Ok(
                            json!({"load": load, "temp": temp, "text": view::cpu_tooltip(load, temp)}),
                        )
                    }
                    Err(e) => Err(CmdError::new("internal", e.to_string())),
                }
            }
            other => Err(CmdError::unknown(format!("no command {other}"))),
        };
        cmd.reply.send(r);
    }

    async fn restore_awake(&mut self) {
        if self.ctx.acting().is_ok() {
            self.awake = Awake::restore(now_whole_s()).await;
        }
        self.ctx.state("power.awake", self.awake.topic());
    }

    async fn end_awake_if_due(&mut self) {
        if self.awake.end_if_due(now_whole_s()).await {
            self.ctx.state("power.awake", self.awake.topic());
        }
    }

    async fn stay_awake(&mut self, args: &Value) -> Result<Value, CmdError> {
        let Some(on) = args.get("on").and_then(Value::as_bool) else {
            return Err(CmdError::bad_request(
                "on: true or false; for_s: seconds, or none for until turned off".into(),
            ));
        };
        let for_s = args.get("for_s").and_then(Value::as_u64).filter(|s| *s > 0);
        self.ctx.acting()?;
        let turned_on = if on {
            let ends = for_s.map_or(Ends::WhenTurnedOff, |s| Ends::At(now_whole_s() + s));
            self.awake.turn_on(ends).await
        } else {
            self.awake.turn_off().await;
            Ok(())
        };
        self.ctx.state("power.awake", self.awake.topic());
        turned_on
            .map(|()| json!({}))
            .map_err(|e| CmdError::new("failed", format!("Couldn't keep the screen awake: {e}")))
    }

    async fn details_open(&mut self, on: bool) -> Result<Value, CmdError> {
        self.details = Some(on);
        if self.ctx.acting().is_ok() {
            let sys = Arc::clone(&self.sys);
            let saved = tokio::task::spawn_blocking(move || {
                sys.save_state(vec![(
                    "details_open",
                    if on { Value::Bool(true) } else { Value::Null },
                )])
            })
            .await;
            if let Ok(Err(e)) = saved {
                log::warn!("power.json: {e}");
            }
        }
        if on {
            self.mem.history_at = None;
        }
        if self.shown {
            self.read(Reader::Panel).await;
        } else if !on {
            self.ctx
                .hub
                .merge_state("power.details", &json!({"open": false}));
        }
        Ok(json!({}))
    }

    async fn apply<F>(&mut self, change: F) -> Result<Value, CmdError>
    where
        F: FnOnce(&Sys) -> Result<(), ApplyError> + Send + 'static,
    {
        self.ctx.acting()?;
        let sys = Arc::clone(&self.sys);
        let applied = tokio::task::spawn_blocking(move || change(&sys))
            .await
            .map_err(|e| CmdError::new("internal", e.to_string()))?;
        self.read(Reader::Bar).await;
        applied
            .map(|()| json!({}))
            .map_err(|e| CmdError::new("failed", e.to_string()))
    }
}

fn performance_flag(hub: &Hub) -> PerformanceFlag {
    let up = hub
        .get(GAME_MODE_TOPIC)
        .and_then(|game_mode| game_mode.get("performance")?.as_bool())
        .unwrap_or(false);
    if up {
        PerformanceFlag::Up
    } else {
        PerformanceFlag::Down
    }
}

fn firmware_usage() -> CmdError {
    let ids: Vec<&str> = FIRMWARE_SWITCHES.iter().map(|switch| switch.id).collect();
    CmdError::bad_request(format!("id: {}; on: true or false", ids.join(", ")))
}

fn open_uevents() -> Option<Uevents> {
    Uevents::open()
        .inspect_err(|e| {
            log::warn!(
                "uevents: {e} (reads every {} s only)",
                BAR_READ_EVERY.as_secs()
            );
        })
        .ok()
}

async fn power_event(u: Option<&Uevents>) -> io::Result<()> {
    match u {
        Some(u) => u.event(POWER_SUPPLY_EVENT, POWER_BURST_SETTLE).await,
        None => future::pending().await,
    }
}

async fn sleep_logged(watch: &mut Option<StateFileWatch>) {
    if let Some(following) = watch {
        match Box::pin(following.changed()).await {
            Ok(()) => return,
            Err(e) => {
                log::warn!("power: the sleep log's watch ended: {e}");
                *watch = None;
            }
        }
    }
    future::pending::<()>().await;
}

async fn profile_changed(p: Option<&mut profile::ProfileWatch>) -> io::Result<()> {
    match p {
        Some(p) => p.changed().await,
        None => future::pending().await,
    }
}
