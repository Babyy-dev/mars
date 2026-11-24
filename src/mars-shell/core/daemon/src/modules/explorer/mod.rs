mod file_manager1;
mod last_folder;
mod request;
#[cfg(test)]
mod tests;

use std::time::Duration;

use mars_core_proto::Kind;
use serde_json::{Value, json};
use tokio::time::Instant;

use crate::mailbox::{Cmd, CmdError};
use crate::module::{BoxFuture, Ctx, Module};
use crate::modules::settings::watched::{self, Watched};
use file_manager1::Owner;
pub(crate) use file_manager1::{gvfs_mounts, is_share, local_path};
use request::{Front, Request};

const APP: &str = "files";
const DESKTOP_ID: &str = "mars-files.desktop";
const LOCK_FILE: &str = "files.pid";
const STATE: &str = "explorer";
const EVENTS: &str = "explorer.events";
const SHOW: &str = "explorer.show";
const RAISE: &str = "explorer.raise";
const CLOSE_ALL: &str = "explorer.close_all";
const HELD_FOR: Duration = Duration::from_secs(5);

pub(super) struct Explorer;

impl Module for Explorer {
    fn id(&self) -> &'static str {
        "explorer"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![(STATE.into(), Kind::State), (EVENTS.into(), Kind::Events)]
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move {
            let (_connection, owner) = file_manager1::served(&ctx).await.unzip();
            let last = tokio::task::spawn_blocking(|| last_folder::read(&last_folder::file()))
                .await
                .unwrap_or_default();
            let mut explorer = Process {
                owner,
                last,
                ..Process::default()
            };
            explorer.publish(&ctx);
            loop {
                let held_until = explorer.held.first().map(|(at, _)| *at + HELD_FOR);
                tokio::select! {
                    ended = explorer.ended(), if explorer.watched.is_some() => {
                        log::info!("explorer ended: {ended}");
                        explorer.gone(&ctx);
                    }
                    () = tokio::time::sleep_until(held_until.unwrap_or_else(Instant::now)),
                        if held_until.is_some() => explorer.drop_expired(&ctx),
                    cmd = ctx.cmd() => explorer.handle(&ctx, cmd),
                }
            }
        })
    }
}

#[derive(Default)]
struct Process {
    owner: Option<Owner>,
    watched: Option<Watched>,
    ready: bool,
    held: Vec<(Instant, Request)>,
    last: Option<String>,
}

impl Process {
    async fn ended(&mut self) -> String {
        match &mut self.watched {
            Some(watched) => watched.ended().await,
            None => std::future::pending().await,
        }
    }

    fn publish(&self, ctx: &Ctx) {
        let (name, owned) = self
            .owner
            .map_or(("", false), |owner| (owner.name, owner.owned));
        ctx.state(
            STATE,
            json!({
                "name": name,
                "owned": owned,
                "running": self.watched.is_some(),
                "ready": self.ready,
                "held": self.held.len(),
            }),
        );
    }

    fn running(&mut self, ctx: &Ctx) -> bool {
        if self
            .watched
            .as_mut()
            .is_some_and(|watched| !watched.alive())
        {
            self.watched = None;
            self.ready = false;
        }
        if self.watched.is_none() {
            self.watched = Watched::adopted(&watched::lock_path(ctx, LOCK_FILE));
        }
        self.watched.is_some()
    }

    fn handle(&mut self, ctx: &Ctx, cmd: Cmd) {
        let answer = match cmd.verb.as_str() {
            SHOW => self.asked(ctx, &cmd.args),
            "explorer.front" => self.front(ctx, &cmd.args),
            CLOSE_ALL => {
                self.close_all(ctx);
                Ok(())
            }
            "explorer.ready" => {
                self.ready = true;
                self.flush(ctx);
                Ok(())
            }
            "explorer.leaving" => {
                self.ready = false;
                Ok(())
            }
            "explorer.went" => self.went(ctx, &cmd.args),
            verb => Err(CmdError::unknown(format!("no command {verb}"))),
        };
        self.publish(ctx);
        cmd.reply.send(answer.map(|()| json!({})));
    }

    fn asked(&mut self, ctx: &Ctx, args: &Value) -> Result<(), CmdError> {
        let asked: Request = serde_json::from_value(args.clone())
            .map_err(|error| CmdError::bad_request(format!("{SHOW}: {error}")))?;
        let request = asked.cleaned();
        if request.is_empty() {
            self.at_last_folder(ctx, request.token);
            return Ok(());
        }
        self.show(ctx, request)
    }

    fn front(&mut self, ctx: &Ctx, args: &Value) -> Result<(), CmdError> {
        let words: Vec<&str> = args
            .get("words")
            .and_then(Value::as_array)
            .map(|words| words.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        match request::front(&words) {
            Some(Front::Open(request)) if request.is_empty() => {
                self.at_last_folder(ctx, request.token);
                Ok(())
            }
            Some(Front::Open(request)) => self.show(ctx, request),
            Some(Front::Toggle) if self.running(ctx) && self.ready => {
                ctx.event(EVENTS, RAISE, json!({}));
                Ok(())
            }
            Some(Front::Toggle) => {
                self.at_last_folder(ctx, None);
                Ok(())
            }
            Some(Front::Close) => {
                self.close_all(ctx);
                Ok(())
            }
            None => Err(CmdError::bad_request(format!(
                "explorer: no front-door words {}",
                words.join(" ")
            ))),
        }
    }

    fn at_last_folder(&mut self, ctx: &Ctx, token: Option<String>) {
        let last = self.last.clone();
        let hub = ctx.hub.clone();
        ctx.spawn(async move {
            let found =
                tokio::task::spawn_blocking(move || last_folder::usable_or_home(last)).await;
            match found {
                Ok(folder) => {
                    let request = Request {
                        folders: vec![folder],
                        token,
                        ..Request::default()
                    };
                    hub.tell("explorer", SHOW, json!(request));
                }
                Err(error) => log::warn!("explorer: finding the last folder: {error}"),
            }
        });
    }

    fn show(&mut self, ctx: &Ctx, request: Request) -> Result<(), CmdError> {
        if self.running(ctx) && self.ready {
            ctx.event(EVENTS, SHOW, json!(request));
            return Ok(());
        }
        let token = request.token.clone();
        self.held.push((Instant::now(), request));
        if self.watched.is_none() {
            self.start(ctx, token.as_deref())?;
        }
        Ok(())
    }

    fn start(&mut self, ctx: &Ctx, token: Option<&str>) -> Result<(), CmdError> {
        self.ready = false;
        match Watched::started(ctx, APP, DESKTOP_ID, token) {
            Ok(started) => {
                self.watched = Some(started);
                Ok(())
            }
            Err(error) => {
                self.held.clear();
                Err(error)
            }
        }
    }

    fn flush(&mut self, ctx: &Ctx) {
        for (_, request) in self.held.drain(..) {
            ctx.event(EVENTS, SHOW, json!(request));
        }
    }

    fn close_all(&mut self, ctx: &Ctx) {
        self.held.clear();
        if self.running(ctx) {
            ctx.event(EVENTS, CLOSE_ALL, json!({}));
        }
    }

    fn went(&mut self, ctx: &Ctx, args: &Value) -> Result<(), CmdError> {
        let folder = args
            .get("folder")
            .and_then(Value::as_str)
            .and_then(request::location)
            .ok_or_else(|| CmdError::bad_request("explorer.went: no folder".into()))?;
        if self.last.as_ref() == Some(&folder) {
            return Ok(());
        }
        self.last = Some(folder.clone());
        ctx.spawn(async move {
            let written = tokio::task::spawn_blocking(move || {
                last_folder::write(&last_folder::file(), &folder)
            })
            .await;
            if let Ok(Err(error)) = written {
                log::warn!("explorer: remembering the last folder: {error}");
            }
        });
        Ok(())
    }

    fn gone(&mut self, ctx: &Ctx) {
        self.watched = None;
        self.ready = false;
        if !self.held.is_empty() {
            let token = self
                .held
                .last()
                .and_then(|(_, request)| request.token.clone());
            if let Err(error) = self.start(ctx, token.as_deref()) {
                log::warn!("explorer: starting again: {}", error.msg);
            }
        }
        self.publish(ctx);
    }

    fn drop_expired(&mut self, ctx: &Ctx) {
        let now = Instant::now();
        let before = self.held.len();
        self.held.retain(|(at, _)| now < *at + HELD_FOR);
        let dropped = before - self.held.len();
        if dropped > 0 {
            log::warn!(
                "explorer: no window process answered within {HELD_FOR:?}: {dropped} requests dropped"
            );
        }
        self.publish(ctx);
    }
}
