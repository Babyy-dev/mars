mod catalog;
mod choosing;
mod download;
pub(in crate::modules) mod following;
mod moving;
mod names;
mod recolouring;
mod setting;
mod state;
mod thumbs;

use std::collections::VecDeque;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use mars_core_proto::Kind;
use serde_json::{Value, json};
use tokio::task::JoinSet;
use tokio::time::Instant;

use crate::mailbox::{Cmd, CmdError};
use crate::module::{BoxFuture, Ctx, DEFAULT_COMMAND_TIMEOUT, Module};
use crate::modules::theme::schemes;
use crate::modules::theme::trial::{Mode, SettingsFiles, TRIAL_FILE};
use crate::util::inotify::{Event, Inotify, dir_changes};
use setting::{Change, Picked, Request};
use state::Busy;
use thumbs::Thumbs;

const SET_TIMEOUT: Duration = Duration::from_mins(3);
const THUMB_TIMEOUT: Duration = Duration::from_mins(2);

pub(super) struct Wallpaper;

impl Module for Wallpaper {
    fn id(&self) -> &'static str {
        "wallpaper"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![("wallpaper".into(), Kind::State)]
    }

    fn timeout(&self, verb: &str) -> Option<Duration> {
        match verb {
            "wallpaper.set" | "wallpaper.try" | "wallpaper.for_scheme" => Some(SET_TIMEOUT),
            "wallpaper.thumb" => Some(THUMB_TIMEOUT),
            "wallpaper.choose" => None,
            _ => Some(DEFAULT_COMMAND_TIMEOUT),
        }
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move {
            let source: Option<Arc<Path>> = schemes::source_dir().map(Arc::from);
            if ctx.acting().is_ok() {
                let files = SettingsFiles::of(&ctx.opts.dir);
                if moving::moved_out_of_the_repo(&files).await {
                    ctx.hub.tell("theme", "theme.apply", json!({}));
                }
                setting::unused_swept(&files).await;
            }
            state::publish(&ctx, Busy::Idle).await;
            let watched = SettingsWatch::added(&ctx)?;
            let mut changes = Changes::default();
            let mut answers = JoinSet::new();
            let mut thumbs = Thumbs::default();
            thumbs.sweep().await;
            loop {
                tokio::select! {
                    Some(_) = changes.running.join_next(), if !changes.running.is_empty() => {
                        changes.start_next(&ctx, source.as_ref()).await;
                    }
                    Some(_) = answers.join_next(), if !answers.is_empty() => {}
                    Some(made) = thumbs.running.join_next(), if !thumbs.running.is_empty() => {
                        match made {
                            Ok(made) => thumbs.finished(made),
                            Err(error) => log::warn!("a thumbnail's task: {error}"),
                        }
                    }
                    () = sleep_until_or_never(thumbs.next_sweep) => thumbs.sweep().await,
                    events = watched.inotify.events() => {
                        if watched.see_change(&events?) {
                            let busy = if changes.running.is_empty() { Busy::Idle } else { Busy::Working };
                            state::publish(&ctx, busy).await;
                        }
                    }
                    cmd = ctx.cmd() => {
                        let busy = if changes.running.is_empty() { Busy::Idle } else { Busy::Working };
                        if cmd.verb == "wallpaper.thumb" {
                            thumbs.ask(cmd);
                            continue;
                        }
                        let Some(change) = routed(&ctx, cmd, busy, &mut answers).await else { continue };
                        changes.waiting.push_back(change);
                        if changes.running.is_empty() {
                            changes.start_next(&ctx, source.as_ref()).await;
                        }
                    }
                }
            }
        })
    }
}

#[derive(Default)]
struct Changes {
    waiting: VecDeque<Cmd>,
    running: JoinSet<()>,
}

impl Changes {
    async fn start_next(&mut self, ctx: &Ctx, source: Option<&Arc<Path>>) {
        let Some(cmd) = self.waiting.pop_front() else {
            state::publish(ctx, Busy::Idle).await;
            return;
        };
        state::publish(ctx, Busy::Working).await;
        let ctx = ctx.clone();
        let source = source.map(Arc::clone);
        self.running.spawn(async move {
            let files = SettingsFiles::of(&ctx.opts.dir);
            let change = Change {
                ctx: &ctx,
                source: source.as_deref(),
                files: &files,
                mode: if cmd.verb == "wallpaper.try" || cmd.args.get("try") == Some(&json!(true)) {
                    Mode::Try
                } else {
                    Mode::Save
                },
            };
            let answer = if cmd.verb == "wallpaper.for_scheme" {
                let scheme = cmd
                    .args
                    .get("scheme")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                change
                    .picked_for_scheme(scheme)
                    .await
                    .map(|picked| match picked {
                        Picked::Changed { replaced } => {
                            json!({"wallpaper": "changed", "replaced": replaced})
                        }
                        Picked::Kept => json!({"wallpaper": "kept"}),
                    })
            } else {
                match Request::from_args(&cmd.args) {
                    Ok(request) => change.picture_set(request).await.map(|()| json!({})),
                    Err(error) => Err(error),
                }
            };
            if let Err(error) = &answer {
                log::info!("{}: {}", cmd.verb, error.msg);
            }
            state::publish(&ctx, Busy::Idle).await;
            cmd.reply.send(answer);
        });
    }
}

async fn routed(ctx: &Ctx, cmd: Cmd, busy: Busy, answers: &mut JoinSet<()>) -> Option<Cmd> {
    match cmd.verb.as_str() {
        "wallpaper.catalog" => {
            answers.spawn(catalog::answer(cmd));
            None
        }
        "wallpaper.choose" => {
            answers.spawn(choosing::answer(ctx.hub.clone(), cmd));
            None
        }
        "wallpaper.follow" => {
            followed(ctx, cmd, busy).await;
            None
        }
        "wallpaper.favourite" => {
            favourite_changed(ctx, cmd, busy).await;
            None
        }
        "wallpaper.strength" => {
            strength_changed(ctx, cmd, busy).await;
            None
        }
        "wallpaper.reread" => {
            state::publish(ctx, busy).await;
            cmd.reply.ok(json!({}));
            None
        }
        "wallpaper.set" | "wallpaper.try" => queued(ctx, cmd),
        "wallpaper.for_scheme" if cmd.from.role.is_none() => queued(ctx, cmd),
        "wallpaper.for_scheme" => {
            cmd.reply.err(CmdError::denied(
                "wallpaper.for_scheme is core's own (theme.try asks it)".into(),
            ));
            None
        }
        verb => {
            let error = CmdError::unknown(format!("no command {verb}"));
            cmd.reply.err(error);
            None
        }
    }
}

fn queued(ctx: &Ctx, cmd: Cmd) -> Option<Cmd> {
    if let Err(error) = ctx.acting() {
        cmd.reply.err(error);
        return None;
    }
    if cmd.verb != "wallpaper.for_scheme"
        && let Err(error) = Request::from_args(&cmd.args)
    {
        cmd.reply.err(error);
        return None;
    }
    Some(cmd)
}

async fn followed(ctx: &Ctx, cmd: Cmd, busy: Busy) {
    if let Err(error) = ctx.acting() {
        return cmd.reply.err(error);
    }
    let Some(on) = cmd.args.get("on").and_then(Value::as_bool) else {
        return cmd
            .reply
            .err(CmdError::bad_request("on: true or false".into()));
    };
    let change = match changing(ctx, &cmd.args) {
        Ok(change) => change,
        Err(error) => return cmd.reply.err(error),
    };
    let answer = change.change().follow_set(on).await;
    if on && answer.is_ok() {
        ctx.hub.tell("theme", "theme.apply", json!({}));
    }
    state::publish(ctx, busy).await;
    cmd.reply.send(answer.map(|()| json!({})));
}

async fn sleep_until_or_never(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

async fn strength_changed(ctx: &Ctx, cmd: Cmd, busy: Busy) {
    if let Err(error) = ctx.acting() {
        return cmd.reply.err(error);
    }
    let strength = match setting::strength_of(cmd.args.get("value")) {
        Ok(Some(strength)) => strength,
        Ok(None) => {
            return cmd
                .reply
                .err(CmdError::bad_request("value: a number from 0 to 1".into()));
        }
        Err(error) => return cmd.reply.err(error),
    };
    let change = match changing(ctx, &cmd.args) {
        Ok(change) => change,
        Err(error) => return cmd.reply.err(error),
    };
    let answer = change.change().strength_set(strength).await;
    if answer.is_ok() {
        ctx.hub.tell("theme", "theme.apply", json!({}));
    }
    state::publish(ctx, busy).await;
    cmd.reply.send(answer.map(|()| json!({})));
}

struct Favourite {
    scheme: String,
    url: String,
    on: bool,
}

fn favourite_of(args: &Value) -> Result<Favourite, CmdError> {
    let scheme = args
        .get("scheme")
        .and_then(Value::as_str)
        .filter(|scheme| schemes::is_scheme_id(scheme))
        .ok_or_else(|| CmdError::bad_request("scheme: a scheme id".into()))?;
    let url = args
        .get("url")
        .and_then(Value::as_str)
        .filter(|url| url.starts_with("https://"))
        .ok_or_else(|| {
            CmdError::bad_request(
                "url: an https address (a picture of your own can't be one)".into(),
            )
        })?;
    let on = args
        .get("on")
        .and_then(Value::as_bool)
        .ok_or_else(|| CmdError::bad_request("on: true or false".into()))?;
    Ok(Favourite {
        scheme: scheme.to_string(),
        url: url.to_string(),
        on,
    })
}

async fn favourite_changed(ctx: &Ctx, cmd: Cmd, busy: Busy) {
    if let Err(error) = ctx.acting() {
        return cmd.reply.err(error);
    }
    let favourite = match favourite_of(&cmd.args) {
        Ok(favourite) => favourite,
        Err(error) => return cmd.reply.err(error),
    };
    let files = SettingsFiles::of(&ctx.opts.dir);
    let answer =
        setting::favourite_set(&files, &favourite.scheme, &favourite.url, favourite.on).await;
    state::publish(ctx, busy).await;
    cmd.reply.send(answer.map(|()| json!({})));
}

struct Changing<'ctx> {
    ctx: &'ctx Ctx,
    files: SettingsFiles,
    mode: Mode,
}

impl Changing<'_> {
    fn change(&self) -> Change<'_> {
        Change {
            ctx: self.ctx,
            source: None,
            files: &self.files,
            mode: self.mode,
        }
    }
}

fn changing<'ctx>(ctx: &'ctx Ctx, args: &Value) -> Result<Changing<'ctx>, CmdError> {
    let mode = match args.get("try") {
        None | Some(Value::Null | Value::Bool(false)) => Mode::Save,
        Some(Value::Bool(true)) => Mode::Try,
        Some(_) => return Err(CmdError::bad_request("try: true or false".into())),
    };
    Ok(Changing {
        ctx,
        files: SettingsFiles::of(&ctx.opts.dir),
        mode,
    })
}

struct SettingsWatch {
    inotify: Inotify,
    saved_folder: Option<i32>,
    core_folder: i32,
    saved_name: String,
}

impl SettingsWatch {
    fn added(ctx: &Ctx) -> std::io::Result<SettingsWatch> {
        let files = SettingsFiles::of(&ctx.opts.dir);
        let inotify = Inotify::new()?;
        let core_folder = inotify.add(&ctx.opts.dir, dir_changes())?;
        let saved_folder = files.saved.parent().and_then(|folder| {
            std::fs::create_dir_all(folder).ok()?;
            inotify.add(folder, dir_changes()).ok()
        });
        let saved_name = files
            .saved
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok(SettingsWatch {
            inotify,
            saved_folder,
            core_folder,
            saved_name,
        })
    }

    fn see_change(&self, events: &[Event]) -> bool {
        events.iter().any(|event| {
            let name = event.name.as_deref();
            (event.wd == self.core_folder && name == Some(TRIAL_FILE))
                || (Some(event.wd) == self.saved_folder && name == Some(self.saved_name.as_str()))
        })
    }
}
