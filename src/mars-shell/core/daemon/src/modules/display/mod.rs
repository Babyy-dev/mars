mod backlight;
mod boost;
mod idle;
mod lights;
mod night_light;
mod night_setting;
mod night_socket;
mod night_state;

#[cfg(test)]
pub(crate) use backlight::floor_of;
pub(crate) use backlight::{
    Backlight, BacklightError, Direction, Step, Stepped, brightnessctl, keyboard_step, read_first,
    read_keyboard, set_level_command, step_command,
};
pub(crate) use lights::{keyboard_light, name_of, panel_backlight};
pub(crate) use night_light::NightLightNow;

use std::fs::File;
use std::io;
use std::io::Read;
use std::io::Seek;
use std::os::fd::OwnedFd;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

use mars_core_proto::Kind;
use serde_json::Value;
use serde_json::json;
use tokio::io::Interest;
use tokio::io::unix::AsyncFd;

use crate::mailbox::Cmd;
use crate::mailbox::CmdError;
use crate::module::BoxFuture;
use crate::module::Ctx;
use crate::module::Module;
use crate::util;
use crate::util::inotify;
use crate::util::inotify::Event;
use crate::util::inotify::Inotify;
use crate::util::inotify::Watch;
use crate::util::py;
use crate::util::sysfs;
use crate::util::xdg;
use backlight::sysroot;
use boost::Boost;
use idle::IdleDim;
use idle::Light;
use night_light::{NightLight, NightShown, REGION};
use night_state::STATE_FILE;

const LOOK_FOR_BACKLIGHT_EVERY: Duration = Duration::from_secs(30);
const NIGHT_LIGHT_SET: &str = "display.nightlight_set";
const VERBS: [&str; 8] = [
    "display.brightness",
    "display.nightlight",
    NIGHT_LIGHT_SET,
    "display.nightlight_preview",
    "display.kbd",
    "display.boost",
    "display.dim",
    "display.undim",
];

pub(super) struct Display;

impl Module for Display {
    fn id(&self) -> &'static str {
        "display"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![("display".into(), Kind::State)]
    }

    fn latest_key(&self, verb: &str, args: &Value) -> Option<String> {
        if verb != NIGHT_LIGHT_SET {
            return Some(verb.to_string());
        }
        let keys: Vec<&str> = args
            .as_object()
            .map(|asked| asked.keys().map(String::as_str).collect())
            .unwrap_or_default();
        Some(format!("{verb} {}", keys.join(",")))
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move { run(ctx).await })
    }
}

#[must_use]
pub(super) fn percent(level: i64, top: i64) -> Option<i64> {
    (top != 0).then(|| py::round(100.0 * level as f64 / top as f64))
}

fn backlight_state(dev: &Path) -> Option<Value> {
    let value = sysfs::int(&dev.join("brightness"))?;
    let top = sysfs::int(&dev.join("max_brightness"))?;
    let name = dev.file_name()?.to_string_lossy().into_owned();
    let level = if top > 0 {
        value as f64 / top as f64
    } else {
        0.0
    };
    Some(json!({
        "device": name, "value": value, "max": top, "level": level, "percent": percent(value, top),
    }))
}

fn keyboard_state(led: &Path) -> Option<Value> {
    let level = sysfs::int(&led.join("brightness"))?;
    let top = sysfs::int(&led.join("max_brightness"))?;
    Some(json!({"level": level, "max": top}))
}

fn read(root: &Path, runtime: &Path, night: &NightShown) -> Value {
    json!({
        "backlight": panel_backlight(root).and_then(|dev| backlight_state(&dev)),
        "kbd": keyboard_light(root).and_then(|led| keyboard_state(&led)),
        "nightlight": night.published(runtime),
    })
}

async fn read_off_the_loop(
    root: &Path,
    runtime: &Path,
    night: NightShown,
) -> anyhow::Result<Value> {
    let (root, runtime) = (root.to_path_buf(), runtime.to_path_buf());
    Ok(tokio::task::spawn_blocking(move || read(&root, &runtime, &night)).await?)
}

fn read_to_rearm(file: &mut File) {
    let mut text = String::new();
    drop(file.read_to_string(&mut text));
}

struct KernelNotified {
    file: File,
    fd: AsyncFd<OwnedFd>,
}

impl KernelNotified {
    fn open(path: &Path) -> io::Result<KernelNotified> {
        let mut file = File::open(path)?;
        read_to_rearm(&mut file);
        let dup: OwnedFd = file.try_clone()?.into();
        // SAFETY: the OwnedFd stays open and keeps its number for as long as the AsyncFd owns it
        let fd = unsafe { AsyncFd::register_with_interest(dup, Interest::PRIORITY)? };
        Ok(KernelNotified { file, fd })
    }

    async fn changed(&mut self) -> io::Result<()> {
        let mut guard = self.fd.ready(Interest::PRIORITY).await?;
        if self.file.rewind().is_ok() {
            read_to_rearm(&mut self.file);
        }
        guard.clear_ready();
        Ok(())
    }
}

async fn changed(attribute: &mut Option<KernelNotified>) -> io::Result<()> {
    match attribute {
        Some(attribute) => attribute.changed().await,
        None => std::future::pending().await,
    }
}

struct Watches {
    backlight: Option<PathBuf>,
    backlight_changed: Option<KernelNotified>,
    keyboard_changed: Option<KernelNotified>,
    backlight_file_wds: Vec<i32>,
}

impl Watches {
    fn open(root: &Path, ino: &Inotify) -> Watches {
        let backlight = panel_backlight(root);
        let backlight_changed = backlight
            .as_ref()
            .and_then(|dev| KernelNotified::open(&dev.join("actual_brightness")).ok());
        let keyboard_changed = keyboard_light(root)
            .and_then(|led| KernelNotified::open(&led.join("brightness_hw_changed")).ok());
        let backlight_file_wds = if backlight_changed.is_none() {
            backlight
                .iter()
                .filter_map(|dev| {
                    ino.add(&dev.join("brightness"), Watch::CLOSE_WRITE | Watch::MODIFY)
                        .ok()
                })
                .collect()
        } else {
            Vec::new()
        };
        Watches {
            backlight,
            backlight_changed,
            keyboard_changed,
            backlight_file_wds,
        }
    }

    fn close(self, ino: &Inotify) {
        for wd in self.backlight_file_wds {
            ino.remove(wd);
        }
    }
}

async fn off_the_loop<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, BacklightError> + Send + 'static,
) -> Result<T, CmdError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| CmdError::new("internal", e.to_string()))?
        .map_err(|e| CmdError::new("failed", e.to_string()))
}

async fn change_brightness(args: &Value) -> Result<Value, CmdError> {
    if let Some(share) = args.get("set").and_then(Value::as_f64) {
        off_the_loop(move || backlight::set_share(share)).await?;
        return Ok(json!({}));
    }
    let step = args
        .get("step")
        .and_then(Value::as_str)
        .and_then(Step::parse)
        .ok_or_else(|| {
            CmdError::bad_request(
                "set: a share of full brightness, or step: up, down, +N or -N".into(),
            )
        })?;
    off_the_loop(move || backlight::step(step)).await?;
    Ok(json!({}))
}

async fn set_keyboard(args: &Value) -> Result<Value, CmdError> {
    let level = args
        .get("level")
        .and_then(Value::as_i64)
        .filter(|level| *level >= 0)
        .ok_or_else(|| CmdError::bad_request("level: the keyboard light's step".into()))?;
    off_the_loop(move || {
        let keyboard = read_keyboard()?.ok_or(BacklightError::NoKeyboardLight)?;
        backlight::set_value(&keyboard, level)
    })
    .await?;
    Ok(json!({}))
}

async fn dim_while_idle(
    args: &Value,
    idle: &mut IdleDim,
    runtime: &Path,
) -> Result<Value, CmdError> {
    let light = args
        .get("light")
        .and_then(Value::as_str)
        .and_then(Light::parse)
        .ok_or_else(|| CmdError::bad_request("light: screen or keyboard".into()))?;
    let Some(now) = off_the_loop(move || light.read()).await? else {
        return Ok(json!({}));
    };
    if let Some(dimmed) = idle.level_to_set(light, &now) {
        keep_levels(idle, runtime);
        off_the_loop(move || backlight::set_value(&now, dimmed)).await?;
    }
    Ok(json!({}))
}

async fn undim(idle: &mut IdleDim, runtime: &Path) -> Value {
    let kept = idle.take_kept();
    keep_levels(idle, runtime);
    for light in kept {
        let put_back = off_the_loop(move || backlight::set_level(&light.device, light.level));
        if let Err(error) = put_back.await {
            log::warn!("display: putting a light back after idle: {}", error.msg);
        }
    }
    json!({})
}

fn keep_levels(idle: &IdleDim, runtime: &Path) {
    if let Err(error) = idle.keep_in(runtime) {
        log::warn!("display: keeping the levels from before idle: {error}");
    }
}

async fn boost(args: &Value, boost: &mut Boost) -> Result<Value, CmdError> {
    let on = args
        .get("on")
        .and_then(Value::as_bool)
        .ok_or_else(|| CmdError::bad_request("on: true or false".into()))?;
    let backlight = off_the_loop(read_first).await?;
    match (on, &backlight) {
        (true, Some(backlight)) => boost.up(backlight),
        (true, None) => {}
        (false, _) => boost.down(backlight.as_ref()),
    }
    Ok(json!({}))
}

async fn take_boost_step(boost: &mut Boost) {
    let Some(value) = boost.take_step() else {
        return;
    };
    let written = off_the_loop(move || match read_first()? {
        Some(backlight) => backlight::set_value(&backlight, value),
        None => Ok(()),
    })
    .await;
    if let Err(error) = written {
        log::warn!("display: the lightbox's brightness: {}", error.msg);
    }
}

async fn ui_went_away(ctx: &Ctx, boost: &mut Boost) {
    let ui_connected = ctx
        .hub
        .get("ui.shown")
        .is_some_and(|shown| shown["ui"] == true);
    if ui_connected || !boost.is_up() {
        return;
    }
    match off_the_loop(read_first).await {
        Ok(backlight) => boost.down(backlight.as_ref()),
        Err(error) => log::warn!("display: putting the brightness back: {}", error.msg),
    }
}

struct Held {
    lightbox: Boost,
    idle: IdleDim,
    night: NightLight,
}

impl Held {
    async fn start(ctx: &Ctx, runtime: &Path) -> anyhow::Result<Held> {
        let held = Held {
            lightbox: Boost::default(),
            idle: IdleDim::kept_in(runtime),
            night: NightLight::start(ctx).await?,
        };
        if ctx.acting().is_ok()
            && let Err(error) = held.night.daemon_follows(runtime).await
        {
            log::warn!("display: {}", error.msg);
        }
        Ok(held)
    }
}

async fn answer_command(
    ctx: &Ctx,
    cmd: &Cmd,
    runtime: &Path,
    held: &mut Held,
) -> Result<Value, CmdError> {
    let verb = cmd.verb.as_str();
    if !VERBS.contains(&verb) {
        return Err(CmdError::unknown(format!("no command {verb}")));
    }
    ctx.acting()?;
    match verb {
        "display.brightness" => change_brightness(&cmd.args).await,
        "display.nightlight" => NightLight::switch(&cmd.args, runtime).await,
        NIGHT_LIGHT_SET => held.night.set(&cmd.args, runtime).await,
        "display.nightlight_preview" => NightLight::preview(&cmd.args, runtime).await,
        "display.kbd" => set_keyboard(&cmd.args).await,
        "display.dim" => dim_while_idle(&cmd.args, &mut held.idle, runtime).await,
        "display.undim" => Ok(undim(&mut held.idle, runtime).await),
        _ => boost(&cmd.args, &mut held.lightbox).await,
    }
}

fn is_ours(events: &[Event], night_light_wd: Option<i32>, watches: &Watches) -> bool {
    events.iter().any(|e| {
        (Some(e.wd) == night_light_wd && e.name_text() == Some(STATE_FILE))
            || watches.backlight_file_wds.contains(&e.wd)
    })
}

async fn answer_and_show(
    ctx: &Ctx,
    cmd: Cmd,
    (root, runtime): (&Path, &Path),
    held: &mut Held,
) -> anyhow::Result<()> {
    let reply = answer_command(ctx, &cmd, runtime, held).await;
    if reply.is_ok() {
        let shown = held.night.shown();
        ctx.state("display", read_off_the_loop(root, runtime, shown).await?);
    }
    cmd.reply.send(reply);
    Ok(())
}

async fn run(ctx: Ctx) -> anyhow::Result<()> {
    let root = sysroot();
    let runtime = xdg::runtime();
    let ino = Inotify::new()?;
    let night_light_wd = ino.add(&runtime, inotify::dir_changes()).ok();
    let mut held = Held::start(&ctx, &runtime).await?;
    let mut ui = ctx.hub.follow(&["ui.shown"]);
    let mut region = ctx.hub.follow(&[REGION]);
    loop {
        let mut watches = Watches::open(&root, &ino);
        ctx.state(
            "display",
            read_off_the_loop(&root, &runtime, held.night.shown()).await?,
        );
        loop {
            tokio::select! {
                r = changed(&mut watches.backlight_changed) => if r.is_err() { break },
                r = changed(&mut watches.keyboard_changed) => if r.is_err() {
                    watches.keyboard_changed = None;
                },
                events = ino.events() => if !is_ours(&events?, night_light_wd, &watches) {
                    continue;
                },
                () = tokio::time::sleep(LOOK_FOR_BACKLIGHT_EVERY), if watches.backlight.is_none() => break,
                () = util::sleep_until(held.lightbox.next_step_at()) => {
                    take_boost_step(&mut held.lightbox).await;
                    continue;
                }
                _ = ui.changed_topics() => {
                    ui_went_away(&ctx, &mut held.lightbox).await;
                    continue;
                }
                _ = region.changed_topics() => if !held.night.clock_changed(&ctx.hub) {
                    continue;
                },
                cmd = ctx.cmd() => {
                    answer_and_show(&ctx, cmd, (&root, &runtime), &mut held).await?;
                    continue;
                }
            }
            ctx.state(
                "display",
                read_off_the_loop(&root, &runtime, held.night.shown()).await?,
            );
        }
        watches.close(&ino);
    }
}
