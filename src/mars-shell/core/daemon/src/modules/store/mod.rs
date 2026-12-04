mod backend;
mod badge;

use std::collections::BTreeMap;

use mars_core_proto::Kind;
use serde_json::{Value, json};

use crate::mailbox::{Cmd, CmdError};
use crate::module::{BoxFuture, Ctx, Module};
use crate::modules::settings::watched::{self, Watched};
use crate::util::state_file_watch::StateFileWatch;
use backend::Backend;

const APP: &str = "store";
const APP_ID: &str = "com.marslinux.store";
const DESKTOP_ID: &str = "com.marslinux.store.desktop";
const LOCK_FILE: &str = "store.pid";
const STATE: &str = "store";
const EVENTS: &str = "store.events";
const BADGE: &str = "store.badge";
const RAISE: &str = "store.raise";
const CLOSE: &str = "store.close";
const ACTING_VERBS: [&str; 2] = ["run", "cancel"];

pub(super) struct Store;

impl Module for Store {
    fn id(&self) -> &'static str {
        "store"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        [
            (STATE, Kind::State),
            (EVENTS, Kind::Events),
            (BADGE, Kind::State),
            ("store.categories", Kind::State),
            ("store.today", Kind::State),
            ("store.recent", Kind::List),
            ("store.category/*", Kind::List),
            ("store.results", Kind::State),
            ("store.app/*", Kind::State),
            ("store.installed", Kind::State),
            ("store.installed.rows", Kind::List),
            ("store.installed.system", Kind::List),
            ("store.job", Kind::State),
        ]
        .into_iter()
        .map(|(name, kind)| (name.to_string(), kind))
        .collect()
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move {
            let mut badge = StateFileWatch::new(badge::folder(), badge::FILE)?;
            badge::publish(&ctx, &badge.path()).await;
            let mut store = Process::default();
            store.keep_backend_with_window(&ctx);
            loop {
                tokio::select! {
                    ended = window_ended(&mut store.window), if store.window.is_some() => {
                        log::info!("store ended: {ended}");
                        store.window = None;
                        store.close_backend();
                    }
                    ended = backend_ended(&mut store.backend), if store.backend.is_some() => {
                        store.backend = None;
                        backend::mark_failed(&ctx, &ended);
                    }
                    changed = badge.changed() => {
                        changed?;
                        badge::publish(&ctx, &badge.path()).await;
                    }
                    cmd = ctx.cmd() => store.handle(&ctx, cmd),
                }
            }
        })
    }
}

#[derive(Default)]
struct Process {
    window: Option<Watched>,
    backend: Option<Backend>,
    open_families: BTreeMap<String, Value>,
}

#[derive(Clone, Copy)]
enum Wanted {
    Open,
    Close,
    Toggle,
}

async fn window_ended(window: &mut Option<Watched>) -> String {
    match window {
        Some(window) => window.ended().await,
        None => std::future::pending().await,
    }
}

async fn backend_ended(backend: &mut Option<Backend>) -> String {
    match backend {
        Some(backend) => backend.ended().await,
        None => std::future::pending().await,
    }
}

impl Process {
    fn window_running(&mut self, ctx: &Ctx) -> bool {
        if self.window.as_mut().is_some_and(|window| !window.alive()) {
            self.window = None;
        }
        if self.window.is_none() {
            self.window = Watched::adopted(&watched::lock_path(ctx, LOCK_FILE));
        }
        self.window.is_some()
    }

    fn keep_backend_with_window(&mut self, ctx: &Ctx) {
        if !self.window_running(ctx) {
            self.close_backend();
            return;
        }
        if self.backend.is_some() {
            return;
        }
        match Backend::started(ctx, &self.open_families) {
            Ok(backend) => self.backend = Some(backend),
            Err(error) => backend::mark_failed(ctx, &error.to_string()),
        }
    }

    fn close_backend(&mut self) {
        if let Some(backend) = self.backend.take() {
            backend.close();
        }
    }

    fn handle(&mut self, ctx: &Ctx, cmd: Cmd) {
        let wanted = match cmd.verb.as_str() {
            "store.open" => Wanted::Open,
            "store.close" => Wanted::Close,
            "store.toggle" => Wanted::Toggle,
            "topic.open" => return self.family_opened(ctx, &cmd.args),
            "topic.close" => return self.family_closed(ctx, &cmd.args),
            _ => return self.ask_backend(ctx, cmd),
        };
        let answer = self.window_wanted(ctx, wanted);
        self.keep_backend_with_window(ctx);
        cmd.reply.send(answer.map(|()| json!({})));
    }

    fn window_wanted(&mut self, ctx: &Ctx, wanted: Wanted) -> Result<(), CmdError> {
        let running = self.window_running(ctx);
        let event = match (wanted, running) {
            (Wanted::Close, false) => return Ok(()),
            (Wanted::Open | Wanted::Toggle, false) => {
                self.window = Some(Watched::started(ctx, APP, DESKTOP_ID, None)?);
                return Ok(());
            }
            (Wanted::Close, true) => CLOSE,
            (Wanted::Toggle, true) if watched::is_focused(ctx, APP_ID) => CLOSE,
            (Wanted::Open | Wanted::Toggle, true) => RAISE,
        };
        ctx.event(EVENTS, event, json!({}));
        Ok(())
    }

    fn family_opened(&mut self, ctx: &Ctx, args: &Value) {
        let Some(topic) = args.get("topic").and_then(Value::as_str) else {
            return;
        };
        let family_args = args.get("args").cloned().unwrap_or_default();
        if let Some(backend) = &self.backend {
            backend.open(ctx, topic, &family_args);
        }
        self.open_families.insert(topic.to_string(), family_args);
    }

    fn family_closed(&mut self, ctx: &Ctx, args: &Value) {
        let Some(topic) = args.get("topic").and_then(Value::as_str) else {
            return;
        };
        self.open_families.remove(topic);
        if let Some(backend) = &self.backend {
            backend.close_family(ctx, topic);
        }
    }

    fn ask_backend(&self, ctx: &Ctx, cmd: Cmd) {
        let Some(op) = cmd.verb.strip_prefix("store.").map(str::to_string) else {
            let error = CmdError::unknown(format!("no command {}", cmd.verb));
            return cmd.reply.err(error);
        };
        if ACTING_VERBS.contains(&op.as_str())
            && let Err(refusal) = ctx.acting()
        {
            return cmd.reply.err(refusal);
        }
        let Some(backend) = &self.backend else {
            let error = CmdError::unavailable("the Store isn't open".to_string());
            return cmd.reply.err(error);
        };
        backend.ask(ctx, &op, cmd);
    }
}
