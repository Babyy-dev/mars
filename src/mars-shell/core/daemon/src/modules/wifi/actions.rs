use std::collections::BTreeMap;
use std::future::Future;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio::time::Instant;
use zbus::zvariant::ObjectPath;

use super::agent::{AGENT_PATH, AgentError, AgentRequest, Passphrase};
use super::root_half::Change;
use super::view::{self, ADAPTER, DEVICE, IWD, KNOWN, NETWORK, OFFLINE, Read, STATION};
use super::{Panel, Watcher};
use crate::args;
use crate::mailbox::{Cmd, CmdError, Reply};
use crate::util::bus_call::{self, CallError, Target};
use crate::util::expiring::Expiring;
use crate::util::send_if_listening;

const ERROR_LASTS: Duration = Duration::from_secs(8);
const JOIN_WITHIN: Duration = Duration::from_mins(3);
const CALL_WITHIN: Duration = Duration::from_secs(25);
const AGENT_MANAGER_PATH: &str = "/net/connman/iwd";
const AGENT_MANAGER: &str = "net.connman.iwd.AgentManager";
const WRONG_PASSWORD: &str = "That password didn't work. Try again.";
const NOT_NOW: &str = "not now";
const CANCELED: &str = "canceled";
const WPS_WITHIN: Duration = Duration::from_secs(130);
const WPS: &str = "net.connman.iwd.SimpleConfiguration";
const SIGN_IN_URL: &str = "http://neverssl.com";
const NEEDS_PASSWORD: &str = "That network needs a password.";
const WPS_NO_ROUTER: &str = "WPS didn't work: no router answered in time";
const WPS_NO_ROUTER_ENDS: [&str; 3] = ["Timeout", "NotFound", "Failed"];
const QUIET_JOIN_ENDS: [&str; 4] = ["Aborted", "Canceled", "InProgress", "Busy"];
const WRONG_PASSWORD_ENDS: [&str; 3] = ["Failed", "Aborted", "Timeout"];
const ALREADY_CONNECTED: &str = "AlreadyConnected";

struct Asking {
    prompt: String,
    network: String,
    answer: Passphrase,
}

pub(super) enum Act {
    Join(String),
    Power,
    Disconnect,
    LeaveToRejoin(String),
    Rejoin(String),
    Forget,
    AutoJoin,
    Hidden(String),
    Wps,
    StopWps,
}

impl Act {
    fn failure(&self, error: &CallError) -> String {
        match self {
            Act::Power if is_blocked(error) => "Wi-Fi is blocked (airplane mode?)".into(),
            Act::Power => format!("Couldn't switch Wi-Fi: {error}"),
            Act::Disconnect => format!("Couldn't disconnect: {error}"),
            Act::LeaveToRejoin(_) | Act::Rejoin(_) => format!("Couldn't rejoin: {error}"),
            Act::Forget => format!("Couldn't forget it: {error}"),
            Act::AutoJoin => format!("Couldn't change Auto-Join: {error}"),
            Act::Join(_) => "Couldn't join".into(),
            Act::Hidden(name) => hidden_failure(name, error),
            Act::Wps if WPS_NO_ROUTER_ENDS.contains(&error.short_name()) => WPS_NO_ROUTER.into(),
            Act::Wps | Act::StopWps => format!("WPS: {error}"),
        }
    }
}

fn hidden_failure(name: &str, error: &CallError) -> String {
    match error.short_name() {
        "NotFound" => format!("No hidden network called “{name}” in range."),
        "NotHidden" | "ServiceSetOverlap" => {
            format!("“{name}” isn't hidden: pick it from the list.")
        }
        "InvalidFormat" => "Passwords are 8 to 63 characters.".into(),
        "Failed" => "Couldn't join. Check the name and password.".into(),
        _ => format!("Couldn't join: {error}"),
    }
}

fn is_blocked(error: &CallError) -> bool {
    error.to_string().to_lowercase().contains("rfkill") || error.short_name() == "NotAvailable"
}

fn join_failure(error_name: &str) -> Option<&'static str> {
    match error_name {
        "NotConfigured" => Some("Enterprise network: needs setup first"),
        "NotSupported" => Some("iwd can't join this kind of network"),
        "InvalidFormat" => Some("Passwords are 8 to 63 characters"),
        "NotFound" => Some("Out of range"),
        "NoAgent" => Some("Couldn't ask for a password"),
        ALREADY_CONNECTED => None,
        _ => Some("Couldn't join"),
    }
}

pub(super) struct Finished {
    act: Act,
    outcome: Result<(), CallError>,
    reply: Reply,
}

pub(super) struct Acting {
    joining: Option<String>,
    rejoining: Option<String>,
    hidden: Option<(String, String)>,
    hidden_needs_password: bool,
    wps: bool,
    asking: Option<Asking>,
    gave: Option<String>,
    ask_note: Option<String>,
    row_errors: BTreeMap<String, Expiring>,
    panel_error: Option<Expiring>,
    finished: mpsc::UnboundedSender<Finished>,
}

impl Acting {
    pub(super) fn new(finished: mpsc::UnboundedSender<Finished>) -> Acting {
        Acting {
            joining: None,
            rejoining: None,
            hidden: None,
            hidden_needs_password: false,
            wps: false,
            asking: None,
            gave: None,
            ask_note: None,
            row_errors: BTreeMap::new(),
            panel_error: None,
            finished,
        }
    }

    fn begin_joining(&mut self, network: &str, note: Option<String>) {
        if !self.is_rejoining(network) {
            self.end_rejoin();
        }
        self.joining = Some(network.to_owned());
        self.ask_note = note;
        self.row_errors.remove(network);
    }

    fn begin_rejoin(&mut self, network: &str) {
        self.begin_joining(network, None);
        self.rejoining = Some(network.to_owned());
    }

    fn is_rejoining(&self, network: &str) -> bool {
        self.rejoining.as_deref() == Some(network)
    }

    fn end_rejoin(&mut self) {
        let Some(network) = self.rejoining.take() else {
            return;
        };
        if self.joining.as_deref() == Some(network.as_str()) {
            self.joining = None;
        }
    }

    fn end_rejoin_if_forgotten(&mut self, known: &str, s: &Read) {
        let forgets_rejoined = s
            .networks
            .iter()
            .any(|n| n.known.as_deref() == Some(known) && self.is_rejoining(&n.path));
        if forgets_rejoined {
            self.end_rejoin();
        }
    }

    fn rejoined<'outcome>(
        &mut self,
        network: &str,
        outcome: &'outcome Result<(), CallError>,
    ) -> Option<&'outcome CallError> {
        if !self.is_rejoining(network) {
            return None;
        }
        self.end_rejoin();
        let gave = self.gave.take().as_deref() == Some(network);
        let error = outcome.as_ref().err()?;
        let name = error.short_name();
        if name == ALREADY_CONNECTED || ends_quietly(name, gave) {
            return None;
        }
        Some(error)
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

    pub(super) fn overlay(&self, s: &Read, state: &mut Value, rows: &mut [Value]) {
        if let Some(error) = &self.panel_error {
            state["error"] = error.text.clone().into();
        }
        let rejoining_network = self
            .rejoining
            .as_deref()
            .and_then(|rejoining| s.networks.iter().find(|n| n.path == rejoining));
        if let Some(network) = rejoining_network {
            state["sub"] = format!("Joining {}…", network.name).into();
        }
        let asking = self.asking.as_ref().map(|a| a.network.as_str());
        for row in rows {
            let id = row["id"].as_str().unwrap_or_default().to_string();
            let joining = self.joining.as_deref() == Some(id.as_str());
            let connecting = s.state == "connecting" && s.connected.as_deref() == Some(id.as_str());
            row["joining"] = joining.into();
            row["asking"] = (asking == Some(id.as_str())).into();
            if asking == Some(id.as_str()) {
                row["sub"] = "Asking for the password".into();
            } else if joining || connecting {
                row["sub"] = "Joining…".into();
            } else if let Some(error) = self.row_errors.get(&id) {
                row["sub"] = error.text.clone().into();
                row["error"] = error.text.clone().into();
            }
        }
    }
}

fn ends_quietly(error_name: &str, gave_password: bool) -> bool {
    !gave_password && QUIET_JOIN_ENDS.contains(&error_name)
}

fn missing(name: &str) -> CmdError {
    CmdError::bad_request(format!("{name}: missing"))
}

fn tell_iwd(answer: Passphrase, passphrase: Result<String, AgentError>) {
    if answer.send(passphrase).is_err() {
        log::debug!("wifi: iwd stopped waiting for the password");
    }
}

impl Watcher {
    pub(super) async fn act(&mut self, cmd: Cmd) {
        if let Err(refused) = self.ctx.acting() {
            return cmd.reply.err(refused);
        }
        let s = view::read(self.objs.as_ref(), &self.signals);
        match cmd.verb.as_str() {
            "wifi.join" => self.join(cmd, &s),
            "wifi.power" => self.power(cmd, &s),
            "wifi.scan" => {
                self.scan_quietly(&s);
                cmd.reply.ok(json!({}));
            }
            "wifi.disconnect" => self.disconnect(cmd, &s),
            "wifi.forget" => self.forget(cmd, &s),
            "wifi.autojoin" => self.autojoin(cmd),
            "wifi.private" => self.change_settings(cmd, Change::address),
            "wifi.configure_ip" => self.change_settings(cmd, Change::ip),
            "wifi.configure_dns" => self.change_settings(cmd, Change::dns),
            "wifi.password" => self.reveal_password(cmd),
            "wifi.join_hidden" => self.join_hidden(cmd, &s),
            "wifi.wps" => self.wps(cmd, &s),
            "wifi.signin" => self.sign_in(cmd),
            "prompt.answer" => self.answer_prompt(cmd),
            "prompt.cancel" => {
                self.cancel_ask();
                cmd.reply.ok(json!({}));
            }
            verb => cmd
                .reply
                .err(CmdError::unavailable(format!("{verb} isn't built yet"))),
        }
        self.publish().await;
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

    fn join(&mut self, cmd: Cmd, s: &Read) {
        let Some(network) = args::lenient_text(&cmd.args, "network").map(String::from) else {
            return cmd.reply.err(missing("network"));
        };
        if s.connected.as_deref() == Some(network.as_str()) && view::joined_states(&s.state) {
            return cmd.reply.ok(json!({"joined": true}));
        }
        if self
            .acting
            .asking
            .as_ref()
            .is_some_and(|asking| asking.network != network)
        {
            self.cancel_ask();
        }
        if self.acting.joining.as_deref() == Some(network.as_str()) {
            return cmd.reply.ok(json!({"joining": true}));
        }
        self.start_join(network, None, cmd.reply);
    }

    fn start_join(&mut self, network: String, note: Option<String>, reply: Reply) {
        self.acting.begin_joining(&network, note);
        self.connect(Act::Join(network.clone()), network, reply);
    }

    fn connect(&self, act: Act, network: String, reply: Reply) {
        let conn = self.conn.clone();
        self.spawn_call(act, reply, async move {
            let target = Target {
                service: IWD,
                path: &network,
                interface: NETWORK,
            };
            bus_call::call(&conn, &target, "Connect", &(), JOIN_WITHIN).await
        });
    }

    pub(super) async fn finished(&mut self, done: Finished) {
        let Finished {
            act,
            outcome,
            reply,
        } = done;
        match (act, outcome) {
            (Act::Join(network), outcome) => self.joined(network, outcome, reply),
            (Act::Hidden(name), outcome) => self.hidden_joined(&name, outcome, reply),
            (Act::Wps, outcome) => self.wps_ended(outcome, reply),
            (Act::LeaveToRejoin(network), outcome) => self.left_to_rejoin(network, outcome),
            (Act::Rejoin(network), outcome) => self.rejoined(network, &outcome),
            (_, Ok(())) => reply.ok(json!({})),
            (act, Err(error)) => {
                let text = self.show_failure(&act, &error);
                reply.err(CmdError::new("failed", text));
            }
        }
        self.publish().await;
    }

    fn show_failure(&mut self, act: &Act, error: &CallError) -> String {
        log::info!("wifi: {error}");
        let text = act.failure(error);
        self.acting.panel_error = Some(Expiring::lasting(text.clone(), ERROR_LASTS));
        text
    }

    fn left_to_rejoin(&mut self, network: String, outcome: Result<(), CallError>) {
        if !self.acting.is_rejoining(&network) {
            return;
        }
        match outcome {
            Ok(()) => self.connect(Act::Rejoin(network.clone()), network, Reply::none()),
            Err(error) => {
                self.acting.end_rejoin();
                self.show_failure(&Act::LeaveToRejoin(network), &error);
            }
        }
    }

    fn rejoined(&mut self, network: String, outcome: &Result<(), CallError>) {
        if let Some(error) = self.acting.rejoined(&network, outcome) {
            self.show_failure(&Act::Rejoin(network), error);
        }
    }

    fn joined(&mut self, network: String, outcome: Result<(), CallError>, reply: Reply) {
        let gave = self.acting.gave.take().as_deref() == Some(network.as_str());
        if self.acting.joining.as_deref() == Some(network.as_str()) {
            self.acting.joining = None;
        }
        let Err(error) = outcome else {
            return reply.ok(json!({"joined": true}));
        };
        let name = error.short_name();
        if ends_quietly(name, gave) {
            return reply.ok(json!({"joined": false}));
        }
        if gave && WRONG_PASSWORD_ENDS.contains(&name) {
            return self.start_join(network, Some(WRONG_PASSWORD.into()), reply);
        }
        let Some(text) = join_failure(name) else {
            return reply.ok(json!({"joined": true}));
        };
        log::info!("wifi: join {network}: {error}");
        self.acting
            .row_errors
            .insert(network, Expiring::lasting(text.into(), ERROR_LASTS));
        reply.ok(json!({"joined": false, "error": text}));
    }

    fn join_hidden(&mut self, cmd: Cmd, s: &Read) {
        let name = args::lenient_text(&cmd.args, "name")
            .map(String::from)
            .unwrap_or_default()
            .trim()
            .to_string();
        if name.is_empty() {
            return cmd.reply.err(missing("name"));
        }
        let Some(device) = s.device.clone() else {
            return cmd.reply.err(CmdError::not_found("no Wi-Fi device".into()));
        };
        if self.acting.hidden.is_some() {
            return cmd.reply.ok(json!({"joining": true}));
        }
        let password = args::lenient_text(&cmd.args, "password")
            .map(String::from)
            .unwrap_or_default();
        self.acting.end_rejoin();
        self.acting.hidden = Some((name.clone(), password));
        self.acting.hidden_needs_password = false;
        let conn = self.conn.clone();
        let asked = name.clone();
        self.spawn_call(Act::Hidden(name), cmd.reply, async move {
            let target = Target {
                service: IWD,
                path: &device,
                interface: STATION,
            };
            bus_call::call(
                &conn,
                &target,
                "ConnectHiddenNetwork",
                &(asked,),
                JOIN_WITHIN,
            )
            .await
        });
    }

    fn hidden_joined(&mut self, name: &str, outcome: Result<(), CallError>, reply: Reply) {
        self.acting.hidden = None;
        let needs_password = std::mem::take(&mut self.acting.hidden_needs_password);
        let Err(error) = outcome else {
            return reply.ok(json!({}));
        };
        log::info!("wifi: hidden {name}: {error}");
        let text = if needs_password {
            NEEDS_PASSWORD.into()
        } else {
            Act::Hidden(name.into()).failure(&error)
        };
        reply.err(CmdError::new("failed", text));
    }

    fn wps(&mut self, cmd: Cmd, s: &Read) {
        let Some(on) = cmd.args.get("on").and_then(Value::as_bool) else {
            return cmd.reply.err(missing("on"));
        };
        let Some(device) = s.device.clone() else {
            return cmd.reply.err(CmdError::not_found("no Wi-Fi device".into()));
        };
        if on && self.acting.wps {
            return cmd.reply.ok(json!({"wps": true}));
        }
        let conn = self.conn.clone();
        if !on {
            return self.spawn_call(Act::StopWps, cmd.reply, async move {
                let target = Target {
                    service: IWD,
                    path: &device,
                    interface: WPS,
                };
                bus_call::call(&conn, &target, "Cancel", &(), CALL_WITHIN).await
            });
        }
        self.acting.end_rejoin();
        self.acting.wps = true;
        self.spawn_call(Act::Wps, cmd.reply, async move {
            let target = Target {
                service: IWD,
                path: &device,
                interface: WPS,
            };
            bus_call::call(&conn, &target, "PushButton", &(), WPS_WITHIN).await
        });
    }

    fn wps_ended(&mut self, outcome: Result<(), CallError>, reply: Reply) {
        self.acting.wps = false;
        match outcome {
            Ok(()) => reply.ok(json!({})),
            Err(error) if error.short_name() == "Aborted" => {
                reply.err(CmdError::new("aborted", "WPS was stopped".into()));
            }
            Err(error) => {
                log::info!("wifi: wps: {error}");
                let text = Act::Wps.failure(&error);
                self.acting.panel_error = Some(Expiring::lasting(text.clone(), ERROR_LASTS));
                reply.err(CmdError::new("failed", text));
            }
        }
    }

    fn sign_in(&mut self, cmd: Cmd) {
        let token = match args::activation_token(&cmd.args) {
            Ok(token) => token,
            Err(error) => return cmd.reply.err(error),
        };
        self.portal_for = None;
        self.ctx.hub.tell(
            "spawn",
            "spawn.open",
            json!({"uri": SIGN_IN_URL, "token": token}),
        );
        cmd.reply.ok(json!({}));
    }

    fn power(&mut self, cmd: Cmd, s: &Read) {
        let Some(on) = cmd.args.get("on").and_then(Value::as_bool) else {
            return cmd.reply.err(missing("on"));
        };
        let Some(device) = s.device.clone() else {
            return cmd.reply.err(CmdError::not_found("no Wi-Fi device".into()));
        };
        let adapter = s.adapter.clone().filter(|_| on && !s.adapter_on);
        if !on {
            self.signals.clear();
            self.acting.end_rejoin();
        }
        let conn = self.conn.clone();
        self.spawn_call(Act::Power, cmd.reply, async move {
            if let Some(adapter) = adapter {
                let target = Target {
                    service: IWD,
                    path: &adapter,
                    interface: ADAPTER,
                };
                bus_call::set_flag(&conn, &target, "Powered", true, CALL_WITHIN).await?;
            }
            let target = Target {
                service: IWD,
                path: &device,
                interface: DEVICE,
            };
            bus_call::set_flag(&conn, &target, "Powered", on, CALL_WITHIN).await
        });
    }

    pub(super) fn scan_quietly(&self, s: &Read) {
        let Some(device) = s.device.clone() else {
            return;
        };
        if OFFLINE.contains(&s.state.as_str()) {
            return;
        }
        let conn = self.conn.clone();
        self.ctx.spawn(async move {
            let target = Target {
                service: IWD,
                path: &device,
                interface: STATION,
            };
            if let Err(error) = bus_call::call(&conn, &target, "Scan", &(), CALL_WITHIN).await {
                log::debug!("wifi: scan: {error}");
            }
        });
    }

    fn disconnect(&mut self, cmd: Cmd, s: &Read) {
        let Some(device) = s.device.clone() else {
            return cmd.reply.err(CmdError::not_found("no Wi-Fi device".into()));
        };
        self.acting.end_rejoin();
        let conn = self.conn.clone();
        self.spawn_call(Act::Disconnect, cmd.reply, async move {
            let target = Target {
                service: IWD,
                path: &device,
                interface: STATION,
            };
            bus_call::call(&conn, &target, "Disconnect", &(), CALL_WITHIN).await
        });
    }

    pub(super) fn rejoin(&mut self, s: &Read) {
        let (Some(device), Some(network)) = (s.device.clone(), s.connected.clone()) else {
            return;
        };
        self.acting.begin_rejoin(&network);
        let conn = self.conn.clone();
        self.spawn_call(Act::LeaveToRejoin(network), Reply::none(), async move {
            let target = Target {
                service: IWD,
                path: &device,
                interface: STATION,
            };
            bus_call::call(&conn, &target, "Disconnect", &(), CALL_WITHIN).await
        });
    }

    fn forget(&mut self, cmd: Cmd, s: &Read) {
        let Some(known) = args::lenient_text(&cmd.args, "known").map(String::from) else {
            return cmd.reply.err(missing("known"));
        };
        self.acting.end_rejoin_if_forgotten(&known, s);
        let conn = self.conn.clone();
        self.spawn_call(Act::Forget, cmd.reply, async move {
            let target = Target {
                service: IWD,
                path: &known,
                interface: KNOWN,
            };
            bus_call::call(&conn, &target, "Forget", &(), CALL_WITHIN).await
        });
    }

    fn autojoin(&self, cmd: Cmd) {
        let (Some(known), Some(on)) = (
            args::lenient_text(&cmd.args, "known").map(String::from),
            cmd.args.get("on").and_then(Value::as_bool),
        ) else {
            return cmd.reply.err(missing("known and on"));
        };
        let conn = self.conn.clone();
        self.spawn_call(Act::AutoJoin, cmd.reply, async move {
            let target = Target {
                service: IWD,
                path: &known,
                interface: KNOWN,
            };
            bus_call::set_flag(&conn, &target, "AutoConnect", on, CALL_WITHIN).await
        });
    }

    pub(super) async fn agent_asks(&mut self, request: AgentRequest) {
        match request {
            AgentRequest::Passphrase { network, answer } => self.ask_passphrase(network, answer),
            AgentRequest::Cancel => self.cancel_ask(),
        }
        self.publish().await;
    }

    fn ask_passphrase(&mut self, network: String, answer: Passphrase) {
        if let Some((_, password)) = &self.acting.hidden {
            if password.is_empty() {
                self.acting.hidden_needs_password = true;
                return tell_iwd(answer, Err(AgentError::Canceled("no password".into())));
            }
            return tell_iwd(answer, Ok(password.clone()));
        }
        let joining_another = self
            .acting
            .joining
            .as_ref()
            .is_some_and(|joining| *joining != network);
        if self.panel == Panel::Hidden || joining_another {
            return tell_iwd(answer, Err(AgentError::Canceled(NOT_NOW.into())));
        }
        self.cancel_ask();
        let s = view::read(self.objs.as_ref(), &self.signals);
        let name = s
            .networks
            .iter()
            .find(|n| n.path == network)
            .map(|n| n.name.as_str());
        let fields = json!({"network": network, "name": name, "note": self.acting.ask_note});
        let prompt = self
            .ctx
            .hub
            .prompt_add(self.ctx.id, "wifi.passphrase", &fields);
        self.acting.joining.get_or_insert_with(|| network.clone());
        self.acting.asking = Some(Asking {
            prompt,
            network,
            answer,
        });
    }

    fn answer_prompt(&mut self, cmd: Cmd) {
        let id = args::lenient_text(&cmd.args, "id").map(String::from);
        let Some(asking) = self
            .acting
            .asking
            .take_if(|asking| Some(&asking.prompt) == id.as_ref())
        else {
            return cmd
                .reply
                .err(CmdError::not_found("no such question from iwd".into()));
        };
        let passphrase = args::lenient_text(&cmd.args, "text")
            .map(String::from)
            .unwrap_or_default();
        if passphrase.is_empty() {
            self.acting.asking = Some(asking);
            return cmd.reply.err(missing("text"));
        }
        self.ctx.hub.prompt_remove(&asking.prompt);
        self.acting.gave = Some(asking.network);
        tell_iwd(asking.answer, Ok(passphrase));
        cmd.reply.ok(json!({}));
    }

    pub(super) fn cancel_ask(&mut self) {
        let Some(asking) = self.acting.asking.take() else {
            return;
        };
        self.ctx.hub.prompt_remove(&asking.prompt);
        tell_iwd(asking.answer, Err(AgentError::Canceled(CANCELED.into())));
    }

    pub(super) fn register_agent(&self) {
        if !self.ctx.opts.may_act(self.ctx.id) {
            return;
        }
        let conn = self.conn.clone();
        self.ctx.spawn(async move {
            let target = Target {
                service: IWD,
                path: AGENT_MANAGER_PATH,
                interface: AGENT_MANAGER,
            };
            let agent = ObjectPath::from_static_str_unchecked(AGENT_PATH);
            match bus_call::call(&conn, &target, "RegisterAgent", &(agent,), CALL_WITHIN).await {
                Err(error) if error.short_name() != "AlreadyExists" => {
                    log::warn!("wifi: no password agent: {error}");
                }
                Ok(()) | Err(_) => {}
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::view::Net;
    use super::*;

    const HOME: &str = "/net/connman/iwd/0/3/686f6d65_psk";
    const CAFE: &str = "/net/connman/iwd/0/3/63616665_psk";
    const HOME_KNOWN: &str = "/net/connman/iwd/686f6d65_psk";

    fn acting() -> Acting {
        Acting::new(mpsc::unbounded_channel().0)
    }

    fn iwd_said(name: &str) -> Result<(), CallError> {
        Err(CallError::Remote {
            name: format!("net.connman.iwd.{name}"),
            text: format!("{name} by iwd"),
        })
    }

    fn joined_home() -> Read {
        let mut s = view::read(None, &BTreeMap::new());
        s.networks.push(Net {
            path: HOME.into(),
            name: "Home".into(),
            kind: "psk".into(),
            known: Some(HOME_KNOWN.into()),
            dbm: None,
            connected: true,
        });
        s
    }

    #[test]
    fn a_disconnect_ends_a_rejoin_so_its_connect_ends_quietly() {
        let mut acting = acting();
        acting.begin_rejoin(HOME);
        assert_eq!(acting.joining.as_deref(), Some(HOME));
        acting.end_rejoin();
        assert_eq!(acting.joining, None);
        assert!(!acting.is_rejoining(HOME));
        assert!(acting.rejoined(HOME, &iwd_said("Failed")).is_none());
    }

    #[test]
    fn a_rejoin_ends_quietly_where_a_join_without_a_password_would() {
        let mut acting = acting();
        for quiet in [
            "Aborted",
            "Canceled",
            "InProgress",
            "Busy",
            ALREADY_CONNECTED,
        ] {
            acting.begin_rejoin(HOME);
            assert!(acting.rejoined(HOME, &iwd_said(quiet)).is_none(), "{quiet}");
        }
        acting.begin_rejoin(HOME);
        let failed = iwd_said("Failed");
        assert!(acting.rejoined(HOME, &failed).is_some());
        assert_eq!(acting.joining, None);
    }

    #[test]
    fn joining_another_network_ends_the_rejoin() {
        let mut acting = acting();
        acting.begin_rejoin(HOME);
        acting.begin_joining(CAFE, None);
        assert!(!acting.is_rejoining(HOME));
        assert_eq!(acting.joining.as_deref(), Some(CAFE));
    }

    #[test]
    fn only_forgetting_the_rejoined_network_ends_the_rejoin() {
        let mut acting = acting();
        let s = joined_home();
        acting.begin_rejoin(HOME);
        acting.end_rejoin_if_forgotten("/net/connman/iwd/63616665_psk", &s);
        assert!(acting.is_rejoining(HOME));
        acting.end_rejoin_if_forgotten(HOME_KNOWN, &s);
        assert!(!acting.is_rejoining(HOME));
        assert_eq!(acting.joining, None);
    }
}
