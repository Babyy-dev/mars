use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;
use tokio::task;
use tokio::time::Instant;

use super::error::VpnError;
use super::model::{self, Files, Paths};
use super::one_change::OneChange;
use super::root_helper;
use super::tunnel::{self, Started};
use super::warp;
use crate::mailbox::{Cmd, CmdError, Reply};
use crate::module::Ctx;
use crate::util::expiring::Expiring;
use crate::util::send_if_listening;

const ERROR_LASTS: Duration = Duration::from_secs(8);

pub(super) enum Action {
    Up(Option<String>),
    Down,
    Toggle,
    Pick(String),
    Killswitch(bool),
    Auto(bool),
    AutoPlace(String),
    Lan(bool),
    Trust { ssid: String, trusted: bool },
    Remove(Vec<String>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Work {
    Tunnel,
    Killswitch,
    Quick,
    AsksPassword,
}

impl Action {
    pub(super) fn from_cmd(cmd: &Cmd, ssid: Option<String>) -> Result<Action, CmdError> {
        let text = |name: &str| cmd.args.get(name).and_then(Value::as_str).map(String::from);
        let on = || {
            cmd.args
                .get("on")
                .and_then(Value::as_bool)
                .ok_or_else(|| CmdError::bad_request("on: true or false".into()))
        };
        let place = || text("place").ok_or_else(|| CmdError::bad_request("place: missing".into()));
        let trust = |trusted: bool| {
            let ssid = text("ssid").filter(|s| !s.is_empty()).or(ssid);
            match ssid {
                Some(ssid) => Ok(Action::Trust { ssid, trusted }),
                None => Err(CmdError::new("failed", VpnError::NotOnWifi.to_string())),
            }
        };
        Ok(match cmd.verb.as_str() {
            "vpn.up" => Action::Up(text("place").filter(|p| !p.is_empty()).map(place_key)),
            "vpn.down" => Action::Down,
            "vpn.toggle" => Action::Toggle,
            "vpn.pick" => Action::Pick(place()?),
            "vpn.killswitch" => Action::Killswitch(on()?),
            "vpn.auto" => Action::Auto(on()?),
            "vpn.auto_place" => Action::AutoPlace(match place()? {
                choice if choice == model::MOST_USED || choice == model::LAST_USED => choice,
                place => place_key(place),
            }),
            "vpn.lan" => Action::Lan(on()?),
            "vpn.trust" => trust(true)?,
            "vpn.untrust" => trust(false)?,
            "vpn.remove" => Action::Remove(names(&cmd.args)?),
            verb => return Err(CmdError::unknown(format!("no command {verb}"))),
        })
    }

    fn work(&self) -> Work {
        match self {
            Action::Up(_) | Action::Down | Action::Toggle | Action::Pick(_) => Work::Tunnel,
            Action::Killswitch(_) => Work::Killswitch,
            Action::Auto(_) | Action::AutoPlace(_) | Action::Lan(_) | Action::Trust { .. } => {
                Work::Quick
            }
            Action::Remove(_) => Work::AsksPassword,
        }
    }

    fn busy_with(&self, files: &Files) -> Option<String> {
        let target = || files.target(&files.profiles()).unwrap_or_default();
        if let Some(place) = self.place() {
            return Some(place.to_string());
        }
        match self {
            Action::Down => Some(String::new()),
            Action::Toggle if tunnel::intends_or_has_tunnel(files) => Some(String::new()),
            Action::Up(None) | Action::Toggle => Some(target()),
            _ => None,
        }
    }

    fn place(&self) -> Option<&str> {
        match self {
            Action::Up(Some(place)) | Action::Pick(place) => Some(place),
            _ => None,
        }
    }

    async fn run(self, paths: Paths, one_change: OneChange) -> Result<(), VpnError> {
        let action = match self {
            Action::Up(Some(place)) | Action::Pick(place) if place == model::WARP_OFFER => {
                Action::Pick(warp::added(&paths).await?)
            }
            action => action,
        };
        task::spawn_blocking(move || action.run_blocking(&paths, &one_change)).await?
    }

    fn run_blocking(self, paths: &Paths, one_change: &OneChange) -> Result<(), VpnError> {
        let _turn = (self.work() != Work::AsksPassword).then(|| one_change.wait_turn());
        match self {
            Action::Up(Some(place)) => tunnel::connect_to(paths, &place, Started::ByHand),
            Action::Down => tunnel::disconnect(paths),
            Action::Toggle if tunnel::intends_or_has_tunnel(&model::read(paths)) => {
                tunnel::disconnect(paths)
            }
            Action::Up(None) | Action::Toggle => tunnel::connect_to_target(paths),
            Action::Pick(place) => pick(paths, &place),
            Action::Killswitch(on) => tunnel::set_killswitch(paths, on),
            Action::Auto(on) => tunnel::set_auto(paths, on),
            Action::AutoPlace(place) => tunnel::set_auto_place(paths, &place),
            Action::Lan(on) => tunnel::set_lan(paths, on),
            Action::Trust { ssid, trusted } => tunnel::set_trusted(paths, &ssid, trusted),
            Action::Remove(names) => remove(paths, &names, one_change),
        }
    }
}

fn place_key(place: String) -> String {
    if place.contains('/') {
        place
    } else {
        format!("server/{place}")
    }
}

fn names(args: &Value) -> Result<Vec<String>, CmdError> {
    let names: Vec<String> = args
        .get("names")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(String::from)
        .collect();
    if names.is_empty() {
        return Err(CmdError::bad_request(
            "names: one server name or more".into(),
        ));
    }
    Ok(names)
}

fn remove(paths: &Paths, names: &[String], one_change: &OneChange) -> Result<(), VpnError> {
    root_helper::installed(paths)?;
    one_change.while_turn(|| tunnel::disconnect_if_using(paths, names));
    tunnel::remove(paths, names)
}

fn pick(paths: &Paths, place: &str) -> Result<(), VpnError> {
    let files = model::read(paths);
    let status = files.status(crate::util::now_s());
    let names = model::resolve(&files.profiles(), Some(place));
    let already_there = matches!(
        status.kind,
        model::StatusKind::On | model::StatusKind::Connecting
    ) && status.name.is_some_and(|name| names.contains(&name));
    if already_there {
        return tunnel::remember_place(paths, place);
    }
    tunnel::connect_to(paths, place, Started::ByHand)
}

pub(super) struct Finished {
    work: Work,
    outcome: Result<(), VpnError>,
    reply: Reply,
}

pub(super) struct Activity {
    busy: Option<String>,
    killswitch_busy: bool,
    error: Option<Expiring>,
    finished: UnboundedSender<Finished>,
    one_change: OneChange,
}

impl Activity {
    pub(super) fn new(finished: UnboundedSender<Finished>, one_change: OneChange) -> Activity {
        Activity {
            busy: None,
            killswitch_busy: false,
            error: None,
            finished,
            one_change,
        }
    }

    pub(super) fn fields(&self, now: Instant) -> Value {
        let error = self
            .error
            .as_ref()
            .filter(|e| e.is_live(now))
            .map(|e| e.text.as_str());
        json!({"busy": self.busy, "killswitch_busy": self.killswitch_busy, "error": error})
    }

    pub(super) fn error_ends(&self) -> Option<Instant> {
        self.error.as_ref().map(|e| e.until)
    }

    pub(super) fn forget_old_error(&mut self, now: Instant) {
        self.error = self.error.take().filter(|e| e.is_live(now));
    }

    pub(super) fn start(&mut self, ctx: &Ctx, paths: &Paths, files: &Files, cmd: Cmd) {
        if let Err(refused) = ctx.acting() {
            return cmd.reply.err(refused);
        }
        let ssid = super::connected_ssid(&ctx.hub);
        let action = match Action::from_cmd(&cmd, ssid) {
            Ok(action) => action,
            Err(refused) => return cmd.reply.err(refused),
        };
        let work = action.work();
        let busy = match work {
            Work::Tunnel => self.busy.is_some(),
            Work::Killswitch => self.killswitch_busy,
            Work::Quick | Work::AsksPassword => false,
        };
        if busy {
            return cmd.reply.err(CmdError::new(
                "busy",
                "the VPN is busy with the last change".into(),
            ));
        }
        match work {
            Work::Tunnel => {
                self.busy = action.busy_with(files);
                self.error = None;
            }
            Work::Killswitch => {
                self.killswitch_busy = true;
                self.error = None;
            }
            Work::Quick | Work::AsksPassword => {}
        }
        let paths = paths.clone();
        let finished = self.finished.clone();
        let one_change = self.one_change.clone();
        let reply = cmd.reply;
        ctx.spawn(async move {
            let outcome = action.run(paths, one_change).await;
            send_if_listening(
                &finished,
                Finished {
                    work,
                    outcome,
                    reply,
                },
            );
        });
    }

    pub(super) fn finished(
        &mut self,
        ctx: &Ctx,
        done: Finished,
    ) -> (Reply, Result<Value, CmdError>) {
        match done.work {
            Work::Tunnel => self.busy = None,
            Work::Killswitch => self.killswitch_busy = false,
            Work::Quick | Work::AsksPassword => {}
        }
        let Err(error) = done.outcome else {
            return (done.reply, Ok(json!({})));
        };
        let text = error.to_string();
        log::info!("vpn: {text}");
        match done.work {
            _ if matches!(error, VpnError::Cancelled) => {}
            Work::AsksPassword => tell_removal_failed(ctx, &text),
            Work::Tunnel | Work::Killswitch => {
                self.error = Some(Expiring::lasting(text.clone(), ERROR_LASTS));
            }
            Work::Quick => {}
        }
        let code = if matches!(error, VpnError::Cancelled) {
            "cancelled"
        } else {
            "failed"
        };
        (done.reply, Err(CmdError::new(code, text)))
    }
}

fn tell_removal_failed(ctx: &Ctx, why: &str) {
    ctx.hub.tell(
        "notify",
        "notify.post",
        json!({"app": "VPN", "summary": "Couldn't remove VPN servers", "body": why,
               "icon": "dialog-warning-symbolic", "key": "mars-vpn"}),
    );
}
