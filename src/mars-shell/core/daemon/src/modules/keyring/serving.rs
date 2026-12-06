use std::collections::{HashMap, VecDeque};

use futures_util::StreamExt;
use serde::Serialize;
use serde_json::json;
use tokio::sync::mpsc;
use tokio::time::Instant;
use zbus::fdo::{DBusProxy, NameOwnerChangedStream, RequestNameFlags, RequestNameReply};
use zbus::message::Flags;
use zbus::names::UniqueName;
use zbus::zvariant::{DynamicType, Value as ZValue};
use zbus::{Connection, Message};

use super::active::{Active, Kind, Stage};
use super::prompter::{
    CALLBACK_INTERFACE, Callback, PROMPTER_PATH, Perform, Prompter, PrompterCall,
};
use super::properties::Properties;
use super::row::{self, PROMPT_KIND};
use super::secret_calls::{self, Learned, RecentCalls, SecretCall, SecretCalls};
use super::secret_exchange::SecretExchange;
use crate::mailbox::{Cmd, CmdError};
use crate::module::Ctx;
use crate::util::name_owner::{self, Change, Watched};
use crate::util::requester::Requester;

pub(super) const TOPIC: &str = "keyring";
const SYSTEM_PROMPTER: &str = "org.gnome.keyring.SystemPrompter";
const PRIVATE_PROMPTER: &str = "org.gnome.keyring.PrivatePrompter";
const CONFIRM_KIND: &str = "confirm";
const PASSWORD_KIND: &str = "password";
const REPLY_NONE: &str = "";
const REPLY_YES: &str = "yes";
const REPLY_NO: &str = "no";
const CALLER_WATCH_QUEUE: usize = 4;
const KEYRING_DAEMON: &str = "/usr/bin/gnome-keyring-daemon";

pub(super) struct Serving {
    ctx: Ctx,
    conn: Connection,
    calls: mpsc::UnboundedReceiver<PrompterCall>,
    owners: NameOwnerChangedStream,
    secret_calls: Option<SecretCalls>,
    waiting: VecDeque<Callback>,
    active: Option<Active>,
    recent: RecentCalls,
}

impl Serving {
    pub(super) async fn start(ctx: Ctx) -> anyhow::Result<Serving> {
        let (calls_tx, calls) = mpsc::unbounded_channel();
        let conn = zbus::connection::Builder::session()?
            .serve_at(PROMPTER_PATH, Prompter { calls: calls_tx })?
            .build()
            .await?;
        let owners = DBusProxy::new(&conn)
            .await?
            .receive_name_owner_changed_with_args(&[(0, SYSTEM_PROMPTER)])
            .await?;
        let secret_calls = SecretCalls::watch()
            .await
            .inspect_err(|error| {
                log::warn!("keyring: can't see which app asks ({error}); prompts won't name it");
            })
            .ok();
        Ok(Serving {
            ctx,
            conn,
            calls,
            owners,
            secret_calls,
            waiting: VecDeque::new(),
            active: None,
            recent: RecentCalls::default(),
        })
    }

    pub(super) async fn run(mut self) -> anyhow::Result<()> {
        self.ask_for_names().await;
        loop {
            tokio::select! {
                Some(call) = self.calls.recv() => self.on_call(call).await,
                cmd = self.ctx.cmd() => self.on_cmd(cmd).await,
                Some(seen) = next_secret_call(self.secret_calls.as_mut()) => self.saw_secret_call(seen).await,
                () = caller_gone(self.active.as_mut()) => {
                    log::warn!("keyring: gnome-keyring left mid-prompt");
                    self.finish_active().await;
                }
                changed = self.owners.next() => {
                    let Some(changed) = changed else { anyhow::bail!("the session bus went away") };
                    let ours = changed.args()?.new_owner().as_ref().map(UniqueName::as_str)
                        == self.conn.unique_name().map(|name| name.as_str());
                    self.publish(ours);
                }
            }
        }
    }

    async fn ask_for_names(&self) {
        let mut ours = false;
        for name in [SYSTEM_PROMPTER, PRIVATE_PROMPTER] {
            let asked = self
                .conn
                .request_name_with_flags(
                    name,
                    RequestNameFlags::AllowReplacement | RequestNameFlags::ReplaceExisting,
                )
                .await;
            match asked {
                Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner) => {
                    ours |= name == SYSTEM_PROMPTER;
                }
                Ok(_) => log::info!("keyring: {name} belongs to another prompter: waiting in line"),
                Err(error) => log::warn!("keyring: asking for {name}: {error}"),
            }
        }
        self.publish(ours);
    }

    fn publish(&self, ours: bool) {
        let prompter = if ours { "ours" } else { "waiting" };
        self.ctx.state(TOPIC, json!({"prompter": prompter}));
    }

    async fn on_call(&mut self, call: PrompterCall) {
        match call {
            PrompterCall::Begin(callback) => {
                if !self.caller_is_keyring(&callback.caller).await {
                    log::warn!(
                        "keyring: {} tried to drive the prompter and isn't gnome-keyring",
                        callback.caller
                    );
                    return;
                }
                self.waiting.push_back(callback);
                self.next_ready().await;
            }
            PrompterCall::Perform(perform) => self.perform(perform),
            PrompterCall::Stop(callback) => self.stop(&callback).await,
        }
    }

    async fn caller_is_keyring(&self, caller: &str) -> bool {
        let Some(pid) = secret_calls::sender_pid(&self.conn, caller).await else {
            return false;
        };
        let Ok(exe) = tokio::fs::read_link(format!("/proc/{pid}/exe")).await else {
            return false;
        };
        exe.to_str()
            .map(|path| path.strip_suffix(" (deleted)").unwrap_or(path))
            .is_some_and(|path| path == KEYRING_DAEMON)
    }

    async fn next_ready(&mut self) {
        while self.active.is_none() {
            let Some(callback) = self.waiting.pop_front() else {
                return;
            };
            match self.activate(callback).await {
                Ok(active) => self.active = Some(active),
                Err(error) => log::warn!("keyring: a prompt couldn't start: {error}"),
            }
        }
    }

    async fn activate(&self, callback: Callback) -> anyhow::Result<Active> {
        let exchange = SecretExchange::new()?;
        let caller_gone = name_owner::stream(
            &self.conn,
            Watched::Name(&callback.caller),
            CALLER_WATCH_QUEUE,
        )
        .await?;
        let begin = exchange.begin();
        self.tell(
            &callback,
            "PromptReady",
            &(REPLY_NONE, no_changes(), begin.as_str()),
        )
        .await?;
        let began = Instant::now();
        Ok(Active {
            callback,
            exchange,
            properties: Properties::default(),
            stage: Stage::Readied,
            row: None,
            failed: 0,
            asked_existing_password: false,
            new_password_blank: false,
            learned: self.recent.guess_for_prompt(began),
            began,
            caller_gone,
        })
    }

    fn perform(&mut self, perform: Perform) {
        let kind = match perform.kind.as_str() {
            PASSWORD_KIND => Kind::Password,
            CONFIRM_KIND => Kind::Confirm,
            _ => {
                let why = format!("no prompt type {}", perform.kind);
                return refuse(perform, &why);
            }
        };
        let Some(active) = self
            .active
            .as_mut()
            .filter(|active| active.callback == perform.callback)
        else {
            return refuse(perform, "not begun prompting for this prompt callback");
        };
        if active.asking().is_some() {
            return refuse(
                perform,
                "already performing a prompt for this prompt callback",
            );
        }
        if let Err(error) = active.exchange.receive(&perform.exchange) {
            return refuse(perform, &error.to_string());
        }
        active.ask(kind, &perform.properties);
        active.learn(self.recent.guess_for_prompt(active.began));
        let fields = row::fields(active, kind);
        match &active.row {
            Some(row) => self.ctx.hub.prompt_update(row, &fields),
            None => active.row = Some(self.ctx.hub.prompt_add(self.ctx.id, PROMPT_KIND, &fields)),
        }
        if perform.accepted.send(Ok(())).is_err() {
            log::debug!("keyring: the prompt's caller stopped waiting for PerformPrompt");
        }
    }

    async fn stop(&mut self, callback: &Callback) {
        self.waiting.retain(|waiting| waiting != callback);
        if self
            .active
            .as_ref()
            .is_some_and(|active| &active.callback == callback)
        {
            self.say_done(callback).await;
            self.finish_active().await;
        }
    }

    async fn finish_active(&mut self) {
        if let Some(row) = self.active.take().and_then(|active| active.row) {
            self.ctx.hub.prompt_remove(&row);
        }
        self.next_ready().await;
    }

    async fn saw_secret_call(&mut self, call: SecretCall) {
        let requester = match secret_calls::sender_pid(&self.conn, &call.sender).await {
            Some(pid) => Requester::of(pid)
                .await
                .map(|requester| requester.to_json()),
            None => None,
        };
        let keyring = match &call.unlocking {
            Some(unlocking) => secret_calls::keyring_name(&self.conn, unlocking).await,
            None => None,
        };
        let learned = self.recent.note(keyring, requester);
        self.teach_active(learned);
    }

    fn teach_active(&mut self, learned: Learned) {
        let Some(active) = self
            .active
            .as_mut()
            .filter(|active| active.began.elapsed() <= secret_calls::FRESH_FOR)
        else {
            return;
        };
        if !active.learn(learned) {
            return;
        }
        if let (Some(row), Some(kind)) = (&active.row, active.asking()) {
            self.ctx.hub.prompt_update(row, &row::fields(active, kind));
        }
    }

    async fn on_cmd(&mut self, cmd: Cmd) {
        match cmd.verb.as_str() {
            "prompt.answer" => self.answer(cmd).await,
            "prompt.cancel" => self.cancel(cmd).await,
            verb => cmd
                .reply
                .err(CmdError::unknown(format!("no command {verb}"))),
        }
    }

    async fn answer(&mut self, cmd: Cmd) {
        let (active, kind) = match asking_for(&mut self.active, &cmd) {
            Ok(asking) => asking,
            Err(error) => return cmd.reply.err(error),
        };
        let text = cmd.args["text"].as_str().unwrap_or_default();
        if kind == Kind::Password && text.is_empty() && !active.properties.password_new {
            return cmd
                .reply
                .err(CmdError::bad_request("the keyring needs a password".into()));
        }
        if let Some(chosen) = cmd.args["chosen"].as_bool() {
            active.properties.choice_chosen = chosen;
        }
        let secret = (kind == Kind::Password).then_some(text);
        let exchange = match active.exchange.send(secret) {
            Ok(exchange) => exchange,
            Err(error) => return cmd.reply.err(CmdError::unavailable(error.to_string())),
        };
        active.stage = Stage::Answered(kind);
        if kind == Kind::Password {
            active.new_password_blank = active.properties.password_new && text.is_empty();
        }
        if let Some(row) = &active.row {
            self.ctx
                .hub
                .prompt_update(row, &json!({"phase": "checking", "error": null}));
        }
        let changed = active.properties.answer_changes(secret);
        let callback = active.callback.clone();
        let body = (REPLY_YES, changed, exchange.as_str());
        self.reply_or_finish(cmd, &callback, &body).await;
    }

    async fn cancel(&mut self, cmd: Cmd) {
        let (active, _) = match asking_for(&mut self.active, &cmd) {
            Ok(asking) => asking,
            Err(error) => return cmd.reply.err(error),
        };
        let exchange = match active.exchange.send(None) {
            Ok(exchange) => exchange,
            Err(error) => return cmd.reply.err(CmdError::unavailable(error.to_string())),
        };
        active.stage = Stage::Refused;
        if let Some(row) = active.row.take() {
            self.ctx.hub.prompt_remove(&row);
        }
        let callback = active.callback.clone();
        let body = (REPLY_NO, no_changes(), exchange.as_str());
        self.reply_or_finish(cmd, &callback, &body).await;
    }

    async fn reply_or_finish<B>(&mut self, cmd: Cmd, callback: &Callback, body: &B)
    where
        B: Serialize + DynamicType,
    {
        match self.tell(callback, "PromptReady", body).await {
            Ok(()) => cmd.reply.ok(json!({})),
            Err(error) => {
                self.finish_active().await;
                cmd.reply.err(CmdError::unavailable(format!(
                    "gnome-keyring didn't get the answer: {error}"
                )));
            }
        }
    }

    async fn tell<B>(&self, callback: &Callback, method: &str, body: &B) -> zbus::Result<()>
    where
        B: Serialize + DynamicType,
    {
        let message = Message::method_call(&callback.path, method)?
            .destination(callback.caller.as_str())?
            .interface(CALLBACK_INTERFACE)?
            .with_flags(Flags::NoReplyExpected)?
            .build(body)?;
        self.conn.send(&message).await
    }

    async fn say_done(&self, callback: &Callback) {
        if let Err(error) = self.tell(callback, "PromptDone", &()).await {
            log::debug!("keyring: PromptDone to {}: {error}", callback.caller);
        }
    }
}

fn asking_for<'active>(
    active: &'active mut Option<Active>,
    cmd: &Cmd,
) -> Result<(&'active mut Active, Kind), CmdError> {
    let id = cmd.args["id"].as_str().unwrap_or_default();
    let not_asking = || CmdError::not_found(format!("{id} isn't asking"));
    let active = active
        .as_mut()
        .filter(|active| active.row.as_deref() == Some(id))
        .ok_or_else(not_asking)?;
    let kind = active.asking().ok_or_else(not_asking)?;
    Ok((active, kind))
}

fn no_changes() -> HashMap<&'static str, ZValue<'static>> {
    HashMap::new()
}

async fn next_secret_call(calls: Option<&mut SecretCalls>) -> Option<SecretCall> {
    match calls {
        Some(calls) => calls.next().await,
        None => std::future::pending().await,
    }
}

async fn caller_gone(active: Option<&mut Active>) {
    let Some(active) = active else {
        return std::future::pending().await;
    };
    while let Some(Ok(message)) = active.caller_gone.next().await {
        if matches!(name_owner::changed(&message), Some(Change::Vanished)) {
            return;
        }
    }
    std::future::pending::<()>().await;
}

fn refuse(perform: Perform, why: &str) {
    if perform.accepted.send(Err(why.to_string())).is_err() {
        log::debug!("keyring: the prompt's caller stopped waiting for PerformPrompt");
    }
}
