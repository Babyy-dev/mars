use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio::time::Instant;
use zbus::zvariant::{ObjectPath, Value as Variant};

use super::Watcher;
use super::agent::{AGENT_PATH, AgentError, AgentRequest, Answer, Answering, Asked, Question};
use super::view::{self, ADAPTER, BLUEZ, DEVICE, Read};
use crate::mailbox::{Cmd, CmdError, Reply};
use crate::util::bus_call::{self, CallError, Target};
use crate::util::expiring::Expiring;
use crate::util::send_if_listening;

const ERROR_LASTS: Duration = Duration::from_secs(8);
const CONNECT_WITHIN: Duration = Duration::from_mins(1);
const PAIR_WITHIN: Duration = Duration::from_secs(150);
const CALL_WITHIN: Duration = Duration::from_secs(25);
const AGENT_MANAGER_PATH: &str = "/org/bluez";
const AGENT_MANAGER: &str = "org.bluez.AgentManager1";
const AGENT_CAPABILITY: &str = "KeyboardDisplay";
const LARGEST_PASSKEY: u32 = 999_999;
const OUT_OF_RANGE: [&str; 4] = [
    "page-timeout",
    "Host is down",
    "abort-by-local",
    "le-connection-abort",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Busy {
    Connecting,
    Disconnecting,
    Pairing,
}

impl Busy {
    fn label(self) -> &'static str {
        match self {
            Busy::Connecting => "Connecting…",
            Busy::Disconnecting => "Disconnecting…",
            Busy::Pairing => "Pairing…",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Busy::Connecting => "connecting",
            Busy::Disconnecting => "disconnecting",
            Busy::Pairing => "pairing",
        }
    }
}

struct Prompt {
    id: String,
    device: String,
    question: Question,
    answer: Option<Answering>,
}

fn prompt_kind(question: Question) -> Option<&'static str> {
    match question {
        Question::Confirm => Some("bt.confirm"),
        Question::Pin => Some("bt.pin"),
        Question::Passkey => Some("bt.passkey"),
        Question::PinShown => Some("bt.pin_shown"),
        Question::PasskeyShown { .. } => Some("bt.passkey_shown"),
        Question::Authorize => None,
    }
}

fn parse_answer(question: Question, text: &str) -> Option<Answer> {
    match question {
        Question::Confirm => Some(Answer::Done),
        Question::Pin => (!text.is_empty()).then(|| Answer::Pin(text.to_string())),
        Question::Passkey => text
            .parse::<u32>()
            .ok()
            .filter(|_| text.bytes().all(|b| b.is_ascii_digit()))
            .filter(|passkey| *passkey <= LARGEST_PASSKEY)
            .map(Answer::Passkey),
        Question::PinShown | Question::PasskeyShown { .. } | Question::Authorize => None,
    }
}

enum PairEnd {
    Paired,
    CalledOff,
    Failed(CallError),
}

impl From<Result<(), CallError>> for PairEnd {
    fn from(outcome: Result<(), CallError>) -> PairEnd {
        match outcome {
            Ok(()) => PairEnd::Paired,
            Err(error) if error.short_name() == "AlreadyExists" => PairEnd::Paired,
            Err(error) => PairEnd::Failed(error),
        }
    }
}

pub(super) enum Act {
    Registered(String),
    Paired(String),
    Connect(String),
    Disconnect(String),
    Forget,
    Power,
}

pub(super) struct Finished {
    act: Act,
    outcome: Result<(), CallError>,
    reply: Reply,
}

pub(super) struct Acting {
    busy: BTreeMap<String, Busy>,
    row_errors: BTreeMap<String, Expiring>,
    panel_error: Option<Expiring>,
    pairing: Option<String>,
    called_off: bool,
    prompt: Option<Prompt>,
    pub discovery: Option<String>,
    finished: mpsc::UnboundedSender<Finished>,
}

fn pair_failure(error_name: &str) -> Option<&'static str> {
    match error_name {
        "AuthenticationCanceled" => None,
        "AuthenticationFailed" => Some("Pairing failed. Was the code right?"),
        "AuthenticationRejected" => Some("It turned the pairing down"),
        "AuthenticationTimeout" => Some("It didn't answer in time"),
        "ConnectionAttemptFailed" => Some("Couldn't reach it. Is it in pairing mode?"),
        _ => Some("Couldn't pair"),
    }
}

fn connect_failure(error: &CallError) -> Option<&'static str> {
    let text = error.to_string();
    match error.short_name() {
        "AlreadyConnected" | "InProgress" => None,
        _ if OUT_OF_RANGE.iter().any(|why| text.contains(why)) => {
            Some("Not in range, or switched off")
        }
        _ if text.contains("profile-unavailable") => Some("Nothing on this computer can use it"),
        "NotReady" => Some("Bluetooth is still starting"),
        _ => Some("Couldn't connect"),
    }
}

fn power_failure(error: &CallError) -> String {
    if error.short_name() == "Blocked" || error.to_string().to_lowercase().contains("rfkill") {
        "Bluetooth is blocked (airplane mode?)".into()
    } else {
        format!("Couldn't switch Bluetooth: {error}")
    }
}

impl Acting {
    pub(super) fn new(finished: mpsc::UnboundedSender<Finished>) -> Acting {
        Acting {
            busy: BTreeMap::new(),
            row_errors: BTreeMap::new(),
            panel_error: None,
            pairing: None,
            called_off: false,
            prompt: None,
            discovery: None,
            finished,
        }
    }

    pub(super) fn next_expiry(&self) -> Option<Instant> {
        self.row_errors
            .values()
            .chain(&self.panel_error)
            .map(|error| error.until)
            .min()
    }

    pub(super) fn expire(&mut self, now: Instant) {
        self.row_errors.retain(|_, error| error.is_live(now));
        self.panel_error = self.panel_error.take().filter(|error| error.is_live(now));
    }

    pub(super) fn overlay(&self, state: &mut Value, rows: &mut [Value]) {
        if let Some(error) = &self.panel_error {
            state["error"] = error.text.clone().into();
        }
        let prompted = self.prompt.as_ref().map(|p| p.device.as_str());
        for row in rows {
            let id = row["id"].as_str().unwrap_or_default().to_string();
            if let Some(busy) = self.busy.get(&id) {
                row["busy"] = busy.name().into();
                row["sub"] = if prompted == Some(id.as_str()) {
                    Value::Null
                } else {
                    busy.label().into()
                };
            } else if let Some(error) = self.row_errors.get(&id) {
                row["sub"] = error.text.clone().into();
                row["error"] = error.text.clone().into();
            }
        }
    }

    fn fail_row(&mut self, device: String, text: &str) {
        self.row_errors
            .insert(device, Expiring::lasting(text.into(), ERROR_LASTS));
    }
}

fn device_arg(cmd: &Cmd) -> Option<String> {
    cmd.args
        .get("device")
        .and_then(Value::as_str)
        .map(String::from)
}

fn tell_bluez(answer: Answering, outcome: Result<Answer, AgentError>) {
    if answer.send(outcome).is_err() {
        log::debug!("bluetooth: BlueZ stopped waiting for an answer");
    }
}

fn device_target(path: &str) -> Target<'_> {
    Target {
        service: BLUEZ,
        path,
        interface: DEVICE,
    }
}

impl Watcher {
    pub(super) fn act(&mut self, cmd: Cmd) {
        if let Err(refused) = self.ctx.acting() {
            return cmd.reply.err(refused);
        }
        let s = view::read(self.objs.as_ref());
        match cmd.verb.as_str() {
            "bluetooth.power" => self.power(cmd, &s),
            "bluetooth.connect" | "bluetooth.disconnect" | "bluetooth.pair" => {
                let Some(device) = device_arg(&cmd) else {
                    return cmd
                        .reply
                        .err(CmdError::bad_request("device: missing".into()));
                };
                self.device_command(cmd, device, &s);
            }
            "bluetooth.forget" => match device_arg(&cmd) {
                Some(device) => self.forget(cmd.reply, device, &s),
                None => cmd
                    .reply
                    .err(CmdError::bad_request("device: missing".into())),
            },
            "bluetooth.cancel_pair" | "prompt.cancel" => {
                self.cancel_pairing();
                cmd.reply.ok(json!({}));
            }
            "prompt.answer" => self.answer_prompt(cmd),
            verb => cmd
                .reply
                .err(CmdError::unknown(format!("no command {verb}"))),
        }
        self.publish();
    }

    fn device_command(&mut self, cmd: Cmd, device: String, s: &Read) {
        if let Some(busy) = self.acting.busy.get(&device) {
            let busy = CmdError::new("busy", format!("{device} is {}", busy.name()));
            return cmd.reply.err(busy);
        }
        if !s.devices.iter().any(|d| d.path == device) {
            return cmd
                .reply
                .err(CmdError::not_found(format!("no device {device}")));
        }
        match cmd.verb.as_str() {
            "bluetooth.pair" => self.pair(device, cmd.reply),
            "bluetooth.disconnect" => self.disconnect(device, cmd.reply),
            _ => self.connect(device, cmd.reply),
        }
    }

    pub(super) fn front(&mut self, words: &[String]) {
        let Some((verb, who)) = words.split_first() else {
            return log::info!("bluetooth: send bluetooth connect|disconnect|pair|forget NAME");
        };
        let who = who.join(" ").to_lowercase();
        let s = view::read(self.objs.as_ref());
        let Some(d) = s
            .devices
            .iter()
            .find(|d| who == d.address.to_lowercase() || who == d.name.to_lowercase())
        else {
            return log::info!("bluetooth: no device {who:?}");
        };
        if let Some(busy) = self.acting.busy.get(&d.path) {
            return log::info!("bluetooth: {} is busy: {}", d.name, busy.name());
        }
        let device = d.path.clone();
        match verb.as_str() {
            "forget" => self.forget(Reply::none(), device, &s),
            "pair" => self.pair(device, Reply::none()),
            "connect" if !d.connected => self.connect(device, Reply::none()),
            "disconnect" if d.connected => self.disconnect(device, Reply::none()),
            "connect" | "disconnect" => {}
            other => log::info!("bluetooth: no verb {other}"),
        }
        self.publish();
    }

    fn spawn_call<F>(&self, act: Act, reply: Reply, call: F)
    where
        F: Future<Output = Result<(), CallError>> + Send + 'static,
    {
        let finished = self.acting.finished.clone();
        self.ctx.spawn(async move {
            let outcome = call.await;
            send_if_listening(
                &finished,
                Finished {
                    act,
                    outcome,
                    reply,
                },
            );
        });
    }

    fn connect(&mut self, device: String, reply: Reply) {
        self.acting.busy.insert(device.clone(), Busy::Connecting);
        self.acting.row_errors.remove(&device);
        let conn = self.conn.clone();
        let path = device.clone();
        self.spawn_call(Act::Connect(device), reply, async move {
            bus_call::call(&conn, &device_target(&path), "Connect", &(), CONNECT_WITHIN).await
        });
    }

    fn disconnect(&mut self, device: String, reply: Reply) {
        self.acting.busy.insert(device.clone(), Busy::Disconnecting);
        self.acting.row_errors.remove(&device);
        let conn = self.conn.clone();
        let path = device.clone();
        self.spawn_call(Act::Disconnect(device), reply, async move {
            bus_call::call(&conn, &device_target(&path), "Disconnect", &(), CALL_WITHIN).await
        });
    }

    fn forget(&self, reply: Reply, device: String, s: &Read) {
        let Some(adapter) = s.adapter.clone() else {
            return reply.err(CmdError::not_found("no Bluetooth adapter".into()));
        };
        let conn = self.conn.clone();
        self.spawn_call(Act::Forget, reply, async move {
            let target = Target {
                service: BLUEZ,
                path: &adapter,
                interface: ADAPTER,
            };
            let device = ObjectPath::try_from(device.as_str())
                .map_err(|error| CallError::Bus(error.into()))?;
            bus_call::call(&conn, &target, "RemoveDevice", &(device,), CALL_WITHIN).await
        });
    }

    fn power(&self, cmd: Cmd, s: &Read) {
        let Some(on) = cmd.args.get("on").and_then(Value::as_bool) else {
            return cmd.reply.err(CmdError::bad_request("on: missing".into()));
        };
        let Some(adapter) = s.adapter.clone() else {
            return cmd
                .reply
                .err(CmdError::not_found("no Bluetooth adapter".into()));
        };
        let conn = self.conn.clone();
        self.spawn_call(Act::Power, cmd.reply, async move {
            let target = Target {
                service: BLUEZ,
                path: &adapter,
                interface: ADAPTER,
            };
            bus_call::set_flag(&conn, &target, "Powered", on, CALL_WITHIN).await
        });
    }

    fn pair(&mut self, device: String, reply: Reply) {
        if let Some(pairing) = &self.acting.pairing {
            return reply.err(CmdError::new("busy", format!("pairing {pairing} first")));
        }
        self.acting.pairing = Some(device.clone());
        self.acting.called_off = false;
        self.acting.busy.insert(device.clone(), Busy::Pairing);
        self.acting.row_errors.remove(&device);
        let conn = self.conn.clone();
        self.spawn_call(Act::Registered(device), reply, async move {
            let target = Target {
                service: BLUEZ,
                path: AGENT_MANAGER_PATH,
                interface: AGENT_MANAGER,
            };
            let agent = ObjectPath::from_static_str_unchecked(AGENT_PATH);
            let body = (agent, AGENT_CAPABILITY);
            match bus_call::call(&conn, &target, "RegisterAgent", &body, CALL_WITHIN).await {
                Err(error) if error.short_name() != "AlreadyExists" => Err(error),
                Ok(()) | Err(_) => Ok(()),
            }
        });
    }

    pub(super) fn finished(&mut self, done: Finished) {
        let Finished {
            act,
            outcome,
            reply,
        } = done;
        match act {
            Act::Registered(device) => self.registered(device, outcome, reply),
            Act::Paired(device) => self.paired(device, outcome.into(), reply),
            Act::Connect(device) => self.connected(device, &outcome, reply),
            Act::Disconnect(device) => {
                self.acting.busy.remove(&device);
                match outcome {
                    Err(error) if error.short_name() != "NotConnected" => {
                        log::info!("bluetooth: disconnect {device}: {error}");
                        self.acting.fail_row(device, "Couldn't disconnect");
                        reply.ok(json!({"disconnected": false, "error": "Couldn't disconnect"}));
                    }
                    Ok(()) | Err(_) => reply.ok(json!({"disconnected": true})),
                }
            }
            Act::Forget => {
                self.reply_or_fail(outcome, reply, |e| format!("Couldn't forget it: {e}"));
            }
            Act::Power => self.reply_or_fail(outcome, reply, power_failure),
        }
        self.publish();
    }

    fn reply_or_fail(
        &mut self,
        outcome: Result<(), CallError>,
        reply: Reply,
        failure: impl FnOnce(&CallError) -> String,
    ) {
        let Err(error) = outcome else {
            return reply.ok(json!({}));
        };
        let text = failure(&error);
        self.acting.panel_error = Some(Expiring::lasting(text.clone(), ERROR_LASTS));
        reply.err(CmdError::new("failed", text));
    }

    fn connected(&mut self, device: String, outcome: &Result<(), CallError>, reply: Reply) {
        self.acting.busy.remove(&device);
        let failure = outcome.as_ref().err().and_then(|error| {
            log::info!("bluetooth: connect {device}: {error}");
            connect_failure(error)
        });
        match failure {
            Some(text) => {
                self.acting.fail_row(device, text);
                reply.ok(json!({"connected": false, "error": text}));
            }
            None => reply.ok(json!({"connected": true})),
        }
    }

    fn registered(&mut self, device: String, outcome: Result<(), CallError>, reply: Reply) {
        if self.acting.called_off {
            return self.paired(device, PairEnd::CalledOff, reply);
        }
        if let Err(error) = outcome {
            return self.paired(device, PairEnd::Failed(error), reply);
        }
        let conn = self.conn.clone();
        let path = device.clone();
        self.spawn_call(Act::Paired(device), reply, async move {
            bus_call::call(&conn, &device_target(&path), "Pair", &(), PAIR_WITHIN).await
        });
    }

    fn paired(&mut self, device: String, end: PairEnd, reply: Reply) {
        self.unregister_agent();
        self.acting.pairing = None;
        self.drop_prompt();
        self.acting.busy.remove(&device);
        let failure = match end {
            PairEnd::Paired => {
                reply.ok(json!({"paired": true}));
                self.trust(&device);
                return self.connect(device, Reply::none());
            }
            PairEnd::CalledOff => None,
            PairEnd::Failed(error) => {
                log::info!("bluetooth: pair {device}: {error}");
                pair_failure(error.short_name())
            }
        };
        if let Some(text) = failure {
            self.acting.fail_row(device, text);
        }
        reply.ok(json!({"paired": false, "error": failure}));
    }

    fn trust(&self, device: &str) {
        let conn = self.conn.clone();
        let path = device.to_string();
        self.ctx.spawn(async move {
            let target = device_target(&path);
            if let Err(error) =
                bus_call::set_flag(&conn, &target, "Trusted", true, CALL_WITHIN).await
            {
                log::info!("bluetooth: trust {path}: {error}");
            }
        });
    }

    fn unregister_agent(&self) {
        let conn = self.conn.clone();
        self.ctx.spawn(async move {
            let target = Target {
                service: BLUEZ,
                path: AGENT_MANAGER_PATH,
                interface: AGENT_MANAGER,
            };
            let agent = ObjectPath::from_static_str_unchecked(AGENT_PATH);
            if let Err(error) =
                bus_call::call(&conn, &target, "UnregisterAgent", &(agent,), CALL_WITHIN).await
            {
                log::debug!("bluetooth: unregistering the agent: {error}");
            }
        });
    }

    pub(super) fn agent_asks(&mut self, request: AgentRequest) {
        match request {
            AgentRequest::Ask(asked) => self.asked(asked),
            AgentRequest::Cancel => self.drop_prompt(),
        }
        self.publish();
    }

    fn asked(&mut self, asked: Asked) {
        let Asked {
            device,
            question,
            code,
            answer,
        } = asked;
        if self.acting.pairing.as_deref() != Some(device.as_str()) {
            let refusal = AgentError::Rejected("not a pairing started here".into());
            return tell_bluez(answer, Err(refusal));
        }
        let Some(kind) = prompt_kind(question) else {
            return tell_bluez(answer, Ok(Answer::Done));
        };
        if !self.shown {
            let refusal = AgentError::Canceled("the panel closed".into());
            return tell_bluez(answer, Err(refusal));
        }
        let answer = if matches!(question, Question::PinShown | Question::PasskeyShown { .. }) {
            tell_bluez(answer, Ok(Answer::Done));
            None
        } else {
            Some(answer)
        };
        self.drop_prompt();
        let entered = match question {
            Question::PasskeyShown { entered } => entered,
            _ => 0,
        };
        let s = view::read(self.objs.as_ref());
        let name = s
            .devices
            .iter()
            .find(|d| d.path == device)
            .map(|d| d.name.as_str());
        let mut prompt = Prompt {
            id: String::new(),
            device,
            question,
            answer,
        };
        let fields =
            json!({"device": prompt.device, "name": name, "code": code, "entered": entered});
        prompt.id = self.ctx.hub.prompt_add(self.ctx.id, kind, &fields);
        self.acting.prompt = Some(prompt);
    }

    fn drop_prompt(&mut self) {
        let Some(prompt) = self.acting.prompt.take() else {
            return;
        };
        self.ctx.hub.prompt_remove(&prompt.id);
        if let Some(answer) = prompt.answer {
            tell_bluez(answer, Err(AgentError::Canceled("canceled".into())));
        }
    }

    fn answer_prompt(&mut self, cmd: Cmd) {
        let id = cmd.args.get("id").and_then(Value::as_str);
        let Some(mut prompt) = self
            .acting
            .prompt
            .take_if(|prompt| Some(prompt.id.as_str()) == id)
        else {
            return cmd
                .reply
                .err(CmdError::not_found("no such question from BlueZ".into()));
        };
        let text = cmd
            .args
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        match (parse_answer(prompt.question, text), prompt.answer.take()) {
            (Some(answer), Some(sender)) => {
                self.ctx.hub.prompt_remove(&prompt.id);
                tell_bluez(sender, Ok(answer));
                cmd.reply.ok(json!({}));
            }
            (_, sender) => {
                prompt.answer = sender;
                self.acting.prompt = Some(prompt);
                cmd.reply.err(CmdError::bad_request(
                    "not an answer BlueZ would take".into(),
                ));
            }
        }
    }

    pub(super) fn cancel_pairing(&mut self) {
        self.drop_prompt();
        let Some(device) = self.acting.pairing.clone() else {
            return;
        };
        if self.acting.called_off {
            return;
        }
        self.acting.called_off = true;
        let conn = self.conn.clone();
        self.ctx.spawn(async move {
            let target = device_target(&device);
            if let Err(error) =
                bus_call::call(&conn, &target, "CancelPairing", &(), CALL_WITHIN).await
            {
                log::debug!("bluetooth: cancel pairing {device}: {error}");
            }
        });
    }

    pub(super) fn follow_discovery(&mut self, s: &Read) {
        if !self.ctx.opts.may_act(self.ctx.id) {
            return;
        }
        if s.state != "on" {
            self.acting.discovery = None;
            return;
        }
        if !self.shown || self.acting.discovery == s.adapter {
            return;
        }
        let Some(adapter) = s.adapter.clone() else {
            return;
        };
        self.acting.discovery = Some(adapter.clone());
        let conn = self.conn.clone();
        self.ctx.spawn(async move {
            let target = Target {
                service: BLUEZ,
                path: &adapter,
                interface: ADAPTER,
            };
            let filter = HashMap::from([("DuplicateData", Variant::from(false))]);
            if let Err(error) = bus_call::call(
                &conn,
                &target,
                "SetDiscoveryFilter",
                &(filter,),
                CALL_WITHIN,
            )
            .await
            {
                log::debug!("bluetooth: discovery filter: {error}");
            }
            match bus_call::call(&conn, &target, "StartDiscovery", &(), CALL_WITHIN).await {
                Err(error) if error.short_name() != "InProgress" => {
                    log::info!("bluetooth: discovery: {error}");
                }
                Ok(()) | Err(_) => {}
            }
        });
    }

    pub(super) fn stop_discovery(&mut self) {
        let Some(adapter) = self.acting.discovery.take() else {
            return;
        };
        let conn = self.conn.clone();
        self.ctx.spawn(async move {
            let target = Target {
                service: BLUEZ,
                path: &adapter,
                interface: ADAPTER,
            };
            if let Err(error) =
                bus_call::call(&conn, &target, "StopDiscovery", &(), CALL_WITHIN).await
            {
                log::debug!("bluetooth: stop discovery: {error}");
            }
        });
    }
}
