mod commands;
mod watched;

use std::path::PathBuf;
use std::process::{Command, Stdio};

use mars_core_proto::Kind;
use serde_json::{Value, json};

use crate::mailbox::{Cmd, CmdError};
use crate::module::{BoxFuture, Ctx, Module};
use crate::modules::theme::trial::SettingsFiles;
use crate::options::Profile;
use crate::util::{self, xdg};
use watched::Watched;

const PROGRAM: &str = "mars-ui";
const APP_ID: &str = "dev.marsian.settings";
const LOCK_FILE: &str = "settings.pid";
const EVENTS: &str = "settings.events";
const RAISE: &str = "settings.raise";
const CLOSE: &str = "settings.close";

pub(super) struct Settings;

impl Module for Settings {
    fn id(&self) -> &'static str {
        "settings"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![(EVENTS.into(), Kind::Events)]
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move {
            let mut window = Window::default();
            if !window.running(&ctx) {
                end_what_the_window_held(&ctx, "no settings window is open");
            }
            loop {
                tokio::select! {
                    ended = window.ended(), if window.watched.is_some() => {
                        window.watched = None;
                        log::info!("settings ended: {ended}");
                        end_what_the_window_held(&ctx, "settings closed without saving");
                    }
                    cmd = ctx.cmd() => window.handle(&ctx, cmd),
                }
            }
        })
    }
}

#[derive(Default)]
struct Window {
    watched: Option<Watched>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Wanted {
    Open,
    Close,
    Toggle,
}

impl Window {
    async fn ended(&mut self) -> String {
        match &mut self.watched {
            Some(watched) => watched.ended().await,
            None => std::future::pending().await,
        }
    }

    fn running(&mut self, ctx: &Ctx) -> bool {
        if self
            .watched
            .as_mut()
            .is_some_and(|watched| !watched.alive())
        {
            self.watched = None;
        }
        if self.watched.is_none() {
            self.watched = Watched::adopted(&lock_path(ctx));
        }
        self.watched.is_some()
    }

    fn handle(&mut self, ctx: &Ctx, cmd: Cmd) {
        let wanted = match cmd.verb.as_str() {
            "settings.open" => Wanted::Open,
            "settings.close" => Wanted::Close,
            "settings.toggle" => Wanted::Toggle,
            "settings.save" | "settings.revert" => return ctx.hub.forward("theme", cmd),
            "settings.commands" => return answer_commands(ctx, cmd),
            verb => {
                let error = CmdError::unknown(format!("no command {verb}"));
                return cmd.reply.err(error);
            }
        };
        let running = self.running(ctx);
        if !running {
            end_what_the_window_held(ctx, "no settings window is open");
        }
        let answer = match (wanted, running) {
            (Wanted::Close, false) => Ok(()),
            (Wanted::Open | Wanted::Toggle, false) => self.started(ctx),
            (Wanted::Open, true) => {
                ctx.event(EVENTS, RAISE, json!({}));
                Ok(())
            }
            (Wanted::Close, true) => {
                ctx.event(EVENTS, CLOSE, json!({}));
                Ok(())
            }
            (Wanted::Toggle, true) => {
                let event = if focused(ctx) { CLOSE } else { RAISE };
                ctx.event(EVENTS, event, json!({}));
                Ok(())
            }
        };
        cmd.reply.send(answer.map(|()| json!({})));
    }

    fn started(&mut self, ctx: &Ctx) -> Result<(), CmdError> {
        let profile = match ctx.opts.profile {
            Profile::Live => "live",
            Profile::Dev | Profile::Test => "dev",
        };
        let mut command = Command::new(PROGRAM);
        command
            .args(["--app", "settings", "--profile", profile, "--socket"])
            .arg(&ctx.opts.socket)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .current_dir(xdg::home());
        super::spawn::child_env(&mut command, None);
        let child = util::spawn_in_own_session(command).map_err(|error| {
            log::warn!("{PROGRAM}: {error}");
            CmdError::new("failed", format!("{PROGRAM}: {error}"))
        })?;
        log::info!("settings started (pid {:?})", child.id());
        self.watched = Some(Watched::Child(child));
        Ok(())
    }
}

fn answer_commands(ctx: &Ctx, cmd: Cmd) {
    ctx.spawn(async move {
        let answer = commands::read()
            .await
            .map(|groups| json!({ "groups": groups }))
            .map_err(|error| CmdError::new("failed", format!("commands: {error}")));
        cmd.reply.send(answer);
    });
}

fn lock_path(ctx: &Ctx) -> PathBuf {
    let folder = ctx.opts.socket.parent().unwrap_or(&ctx.opts.dir);
    folder.join(LOCK_FILE)
}

fn end_what_the_window_held(ctx: &Ctx, why: &str) {
    if SettingsFiles::of(&ctx.opts.dir).trying() {
        log::info!("{why} while a choice is tried: the saved one comes back");
        ctx.hub.tell("theme", "settings.revert", json!({}));
    }
    ctx.hub.tell("arrangement", "arrangement.revert", json!({}));
    ctx.hub.tell("link", "link.cancel", json!({}));
}

fn focused(ctx: &Ctx) -> bool {
    ctx.hub
        .get("hypr.active")
        .is_some_and(|active| active.get("class").and_then(Value::as_str) == Some(APP_ID))
}
