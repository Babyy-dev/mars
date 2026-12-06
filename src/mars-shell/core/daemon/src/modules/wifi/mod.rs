mod actions;
mod agent;
mod doorbell;
#[cfg(test)]
mod goldens;
mod hotspot;
mod join_code;
mod portal;
mod root_half;
mod settings;
mod signal;
pub(super) mod uplink;
pub(super) mod view;

use std::collections::{BTreeMap, HashMap};
use std::env;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;
use tokio::fs;

use mars_core_proto::Kind;
use serde_json::{Map, Value, json};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::task;
use tokio::time::{self, Instant};
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

use crate::hub::Shown;
use crate::mailbox::{Cmd, CmdError};
use crate::module::{BoxFuture, Ctx, DEFAULT_COMMAND_TIMEOUT, Module};
use crate::modules::media::mpris::json_of;
use crate::util::inotify::{self, Inotify};
use crate::util::now_s;
use crate::util::objmgr::{self, Objects};
use crate::util::py;
use crate::util::sleep_until;
use crate::util::xdg;
use actions::{Acting, Finished};
use agent::{AGENT_PATH, Agent, AgentRequest};
use doorbell::Doorbell;
use mars_fetch::http::{self, Http};
use settings::SettingsPages;
use signal::{SIGNAL_AGENT_PATH, SignalLevels};
use uplink::{Uplink, UplinkWatch};

const LINK_REFRESH_MAIN: Duration = Duration::from_secs(6);
const LINK_REFRESH_DETAILS: Duration = Duration::from_secs(2);
const REWATCH: Duration = Duration::from_secs(30);
const ADDRESSES_SETTLE: Duration = Duration::from_secs(20);
const SIGNAL_LEVEL_PER_DBM: f64 = 100.0;
const DNS_SERVERS_SHOWN: usize = 2;
const HOTSPOT_INTERFACE: &str = "ap0";
const ANSWERED_WHEN_DONE: [&str; 5] = [
    "wifi.join",
    "wifi.private",
    "wifi.configure_ip",
    "wifi.configure_dns",
    "wifi.password",
];

pub(super) struct Wifi;

impl Module for Wifi {
    fn id(&self) -> &'static str {
        "wifi"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![
            ("wifi".into(), Kind::State),
            ("wifi.networks".into(), Kind::List),
            ("wifi.saved".into(), Kind::List),
            ("wifi.link".into(), Kind::State),
            ("wifi.bar".into(), Kind::State),
            ("wifi.hotspot".into(), Kind::State),
            ("hotspot".into(), Kind::State),
            (settings::FAMILY.into(), Kind::State),
        ]
    }

    fn timeout(&self, verb: &str) -> Option<Duration> {
        (!ANSWERED_WHEN_DONE.contains(&verb)).then_some(DEFAULT_COMMAND_TIMEOUT)
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move { Watcher::new(ctx).await?.run().await })
    }
}

fn hotspot_state_path() -> PathBuf {
    env::var_os("MARS_HOTSPOT_STATE")
        .filter(|v| !v.is_empty())
        .map_or_else(
            || PathBuf::from("/run/mars-hotspot/state.json"),
            PathBuf::from,
        )
}

fn hotspot_settings_path() -> PathBuf {
    xdg::config().join("mars/hotspot.json")
}

async fn hotspot_state(path: &Path) -> hotspot::HotspotState {
    match fs::read_to_string(path).await {
        Ok(text) => hotspot::HotspotState::read(&text),
        Err(_) => hotspot::HotspotState::off(),
    }
}

fn watch_hotspot_settings(inotify: &Inotify) {
    let Some(settings_dir) = hotspot_settings_path().parent().map(Path::to_path_buf) else {
        return;
    };
    if let Err(e) = inotify.add(&settings_dir, inotify::dir_changes()) {
        log::debug!("wifi: hotspot settings not watched: {e}");
    }
}

fn output_of(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .stderr(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

fn subnet_mask(prefix: u64) -> Option<String> {
    let host_bits = 32_u32.checked_sub(u32::try_from(prefix).ok()?)?;
    let mask = u32::MAX.checked_shl(host_bits).unwrap_or(0);
    Some(Ipv4Addr::from(mask).to_string())
}

fn addresses(ifname: &str) -> Map<String, Value> {
    let run = |args: &[&str]| output_of(args[0], &args[1..]);
    let mut out = Map::new();
    for k in ["ip4", "ip6", "router", "dns"] {
        out.insert(k.into(), Value::Null);
    }
    let addr = run(&["ip", "-j", "addr", "show", "dev", ifname]);
    let routes = run(&["ip", "-j", "route", "show", "default", "dev", ifname]);
    if let (Ok(Value::Array(links)), Ok(routes)) = (
        serde_json::from_str::<Value>(if addr.is_empty() { "[]" } else { &addr }),
        serde_json::from_str::<Value>(if routes.is_empty() { "[]" } else { &routes }),
    ) {
        for link in &links {
            for a in link
                .get("addr_info")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let fam = a.get("family").and_then(Value::as_str);
                if fam == Some("inet") && out["ip4"].is_null() {
                    out.insert("ip4".into(), a.get("local").cloned().unwrap_or(Value::Null));
                    let prefix = a.get("prefixlen").and_then(Value::as_u64);
                    out.insert("mask".into(), prefix.and_then(subnet_mask).into());
                } else if fam == Some("inet6")
                    && a.get("scope").and_then(Value::as_str) == Some("global")
                    && out["ip6"].is_null()
                {
                    out.insert("ip6".into(), a.get("local").cloned().unwrap_or(Value::Null));
                }
            }
        }
        if let Some(gw) = routes
            .as_array()
            .into_iter()
            .flatten()
            .find_map(|r| r.get("gateway").filter(|g| py::truthy(g)).cloned())
        {
            out.insert("router".into(), gw);
        }
    }
    let dns = run(&["resolvectl", "dns", ifname]);
    let servers: Vec<&str> = dns
        .split_once(':')
        .map_or("", |(_, r)| r)
        .split_whitespace()
        .collect();
    if !servers.is_empty() {
        let shown = &servers[..servers.len().min(DNS_SERVERS_SHOWN)];
        out.insert("dns".into(), shown.join(", ").into());
        out.insert("dns_servers".into(), servers.into());
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Panel {
    Hidden,
    Main,
    Details,
    Hotspot,
}

impl Panel {
    fn from_shown(shown: &Shown) -> Panel {
        if shown.contains("wifi.details") {
            Panel::Details
        } else if shown.contains("wifi.hotspot") {
            Panel::Hotspot
        } else if shown.contains("wifi") {
            Panel::Main
        } else {
            Panel::Hidden
        }
    }

    fn link_refresh(self) -> Option<Duration> {
        match self {
            Panel::Hidden => None,
            Panel::Main => Some(LINK_REFRESH_MAIN),
            Panel::Details | Panel::Hotspot => Some(LINK_REFRESH_DETAILS),
        }
    }
}

enum LinkRefresh {
    Keep,
    Stop,
    Now,
}

impl LinkRefresh {
    fn next_link(self, planned: Option<Instant>) -> Option<Instant> {
        match self {
            LinkRefresh::Keep => planned,
            LinkRefresh::Stop => None,
            LinkRefresh::Now => Some(Instant::now()),
        }
    }
}

struct Watcher {
    ctx: Ctx,
    conn: zbus::Connection,
    updates: UnboundedReceiver<objmgr::Update>,
    objs: Option<Objects>,
    signals: BTreeMap<String, f64>,
    diag: Option<Map<String, Value>>,
    info: Map<String, Value>,
    info_for: Option<String>,
    info_read_at: Option<Instant>,
    info_settles_by: Option<Instant>,
    http: Arc<dyn Http>,
    portal: Option<bool>,
    portal_for: Option<String>,
    portal_at: Option<Instant>,
    portal_answers: UnboundedSender<(String, Option<bool>)>,
    portal_heard: UnboundedReceiver<(String, Option<bool>)>,
    order: view::Order,
    panel: Panel,
    levels_asked: bool,
    was_scanning: bool,
    hotspot: hotspot::HotspotState,
    stations: Vec<hotspot::Station>,
    bound: Map<String, Value>,
    hotspot_asked: Option<hotspot::Asked>,
    hotspot_failures_from: f64,
    acting: Acting,
    finished: UnboundedReceiver<Finished>,
    agent_requests: UnboundedReceiver<AgentRequest>,
    signal: SignalLevels,
    doorbell: Option<Doorbell>,
    doorbell_news: UnboundedReceiver<doorbell::News>,
    uplink: Uplink,
    uplink_watch: UplinkWatch,
    settings: SettingsPages,
}

impl Watcher {
    async fn new(ctx: Ctx) -> anyhow::Result<Watcher> {
        let conn = objmgr::system_bus().await?;
        let updates = objmgr::mirror(conn.clone(), view::IWD).await?;
        let (agent_tx, agent_requests) = mpsc::unbounded_channel();
        let signal = SignalLevels::new();
        let (doorbell_tx, doorbell_news) = mpsc::unbounded_channel();
        let mut doorbell = None;
        if ctx.opts.may_act(ctx.id) {
            let agent = Agent { requests: agent_tx };
            conn.object_server().at(AGENT_PATH, agent).await?;
            conn.object_server()
                .at(SIGNAL_AGENT_PATH, signal.agent())
                .await?;
            doorbell = Doorbell::connect(&ctx, doorbell_tx)
                .await
                .inspect_err(|error| log::warn!("wifi: no hotspot doorbell: {error}"))
                .ok();
        }
        let (finished_tx, finished) = mpsc::unbounded_channel();
        let (portal_answers, portal_heard) = mpsc::unbounded_channel();
        let uplink_watch = UplinkWatch::follow(&ctx, conn.clone());
        Ok(Watcher {
            ctx,
            conn,
            updates,
            objs: None,
            signals: BTreeMap::new(),
            diag: None,
            info: Map::new(),
            info_for: None,
            info_read_at: None,
            info_settles_by: None,
            http: Arc::from(http::from_env()),
            portal: None,
            portal_for: None,
            portal_at: None,
            portal_answers,
            portal_heard,
            order: view::Order::default(),
            panel: Panel::Hidden,
            levels_asked: false,
            was_scanning: false,
            hotspot: hotspot_state(&hotspot_state_path()).await,
            stations: Vec::new(),
            bound: Map::new(),
            hotspot_asked: None,
            hotspot_failures_from: now_s(),
            acting: Acting::new(finished_tx),
            finished,
            agent_requests,
            signal,
            doorbell,
            doorbell_news,
            uplink: Uplink::default(),
            uplink_watch,
            settings: SettingsPages::new(),
        })
    }

    async fn run(mut self) -> anyhow::Result<()> {
        let mut shown_rx = self.ctx.shown();
        self.panel = Panel::from_shown(&shown_rx.borrow());
        let state_path = hotspot_state_path();
        let inotify = Inotify::new()?;
        let mut state_folder = hotspot::StateFolder::follow(&inotify);
        watch_hotspot_settings(&inotify);
        let mut link_at: Option<Instant> = None;
        self.ring_doorbell();
        self.publish().await;
        loop {
            tokio::select! {
                update = self.updates.recv() => {
                    let Some(objects) = update else { anyhow::bail!("the system bus went away") };
                    self.iwd_changed(objects).await;
                    if self.panel != Panel::Hidden {
                        link_at.get_or_insert_with(Instant::now);
                    }
                }
                events = inotify.events() => {
                    state_folder.heard(&events?);
                    self.reread_hotspot(&state_path).await;
                }
                () = sleep_until(self.hotspot_asked.as_ref().map(hotspot::Asked::deadline)) => {
                    self.reread_hotspot(&state_path).await;
                }
                () = time::sleep(REWATCH), if !state_folder.is_followed() => {
                    if state_folder.follow_again(&inotify) {
                        self.reread_hotspot(&state_path).await;
                    }
                }
                () = sleep_until(link_at) => {
                    link_at = self.panel.link_refresh().map(|every| Instant::now() + every);
                    self.link().await;
                }
                changed = shown_rx.changed() => {
                    changed?;
                    let panel = Panel::from_shown(&shown_rx.borrow());
                    link_at = self.panel_changed(panel).await.next_link(link_at);
                }
                cmd = self.ctx.cmd() => self.answer(cmd).await,
                Some(done) = self.finished.recv() => self.finished(done).await,
                Some((network, captive)) = self.portal_heard.recv() => {
                    self.portal_answered(&network, captive).await;
                }
                Some(request) = self.agent_requests.recv() => self.agent_asks(request).await,
                Some(news) = self.signal.news.recv() => self.signal_heard(news).await,
                Some(news) = self.doorbell_news.recv() => self.doorbell_heard(news).await,
                Some(uplink) = self.uplink_watch.news.recv() => self.uplink_changed(uplink).await,
                Some(heard) = self.settings.reads.join_next() => self.settings_heard(heard),
                Some(done) = self.settings.changes.join_next() => self.settings_changed(done).await,
                Some(done) = self.settings.reveals.join_next() => settings::password_revealed(done),
                () = sleep_until(self.acting.next_expiry()) => {
                    self.acting.expire(Instant::now());
                    self.publish().await;
                }
            }
        }
    }

    async fn reread_hotspot(&mut self, state_path: &Path) {
        self.hotspot = hotspot_state(state_path).await;
        self.settle_hotspot_ask(Instant::now());
        self.ring_doorbell();
        self.publish().await;
    }

    async fn iwd_changed(&mut self, objects: Option<Objects>) {
        let iwd_came = self.objs.is_none() && objects.is_some();
        self.objs = objects;
        self.read_saved_again();
        if iwd_came {
            self.register_agent();
            self.signal.forget_registration();
        }
        self.after_change().await;
    }

    async fn panel_changed(&mut self, panel: Panel) -> LinkRefresh {
        let was_hidden = self.panel == Panel::Hidden;
        self.panel = panel;
        if panel == Panel::Hidden {
            self.cancel_ask();
            self.publish().await;
            return LinkRefresh::Stop;
        }
        if !was_hidden {
            return LinkRefresh::Keep;
        }
        self.levels_asked = false;
        self.after_change().await;
        LinkRefresh::Now
    }

    async fn answer(&mut self, cmd: Cmd) {
        let verb = cmd.verb.as_str();
        if verb == "topic.open" {
            return self.settings_opened(&cmd.args);
        }
        if verb == "topic.close" {
            return self.settings_closed(&cmd.args);
        }
        if ["hotspot.qr", "hotspot.random_password"].contains(&verb) {
            return self.hotspot_act(cmd).await;
        }
        if verb.starts_with("hotspot.") {
            if let Err(refused) = self.ctx.acting() {
                return cmd.reply.err(refused);
            }
            return self.hotspot_act(cmd).await;
        }
        if verb.starts_with("wifi.") || verb.starts_with("prompt.") {
            return self.act(cmd).await;
        }
        let refusal = CmdError::unknown(format!("no command {verb}"));
        cmd.reply.err(refusal);
    }

    async fn after_change(&mut self) {
        let s = view::read(self.objs.as_ref(), &self.signals);
        if self.panel != Panel::Hidden {
            let offline = view::OFFLINE.contains(&s.state.as_str());
            let scan_finished = self.was_scanning && !s.scanning;
            let opening = !self.levels_asked && !offline;
            if opening || scan_finished {
                self.levels_asked = true;
                self.ask_signal_levels(&s).await;
            }
            if opening && self.ctx.opts.may_act(self.ctx.id) {
                self.scan_quietly(&s);
            }
        }
        self.was_scanning = s.scanning;
        self.follow_signal_of(&s);
        self.publish().await;
    }

    async fn ask_signal_levels(&mut self, s: &view::Read) {
        let Some(dev) = &s.device else { return };
        if let Ok(list) = objmgr::get::<Vec<(OwnedObjectPath, i16)>>(
            &self.conn,
            view::IWD,
            dev,
            view::STATION,
            "GetOrderedNetworks",
        )
        .await
        {
            self.signals = list
                .into_iter()
                .map(|(p, level)| (p.to_string(), f64::from(level) / SIGNAL_LEVEL_PER_DBM))
                .collect();
        }
    }

    async fn link(&mut self) {
        self.poll_hotspot().await;
        let s = view::read(self.objs.as_ref(), &self.signals);
        if !view::joined_states(&s.state) {
            self.diag = None;
            self.portal_for = None;
            self.portal = None;
            self.publish().await;
            return;
        }
        let Some(dev) = s.device.as_ref() else { return };
        let diagnostics = objmgr::get::<HashMap<String, OwnedValue>>(
            &self.conn,
            view::IWD,
            dev,
            view::DIAG,
            "GetDiagnostics",
        )
        .await;
        self.diag = diagnostics
            .ok()
            .map(|m| m.into_iter().map(|(k, v)| (k, json_of(&v))).collect());
        if self.info_for != s.connected || self.addresses_unsettled() {
            self.info_for.clone_from(&s.connected);
            let ifname = s.ifname;
            if let Ok(info) = task::spawn_blocking(move || addresses(&ifname)).await {
                self.info = info;
                self.info_read_at = Some(Instant::now());
            }
        }
        self.look_for_portal(s.connected.as_deref());
        self.publish().await;
    }

    fn addresses_changed(&mut self) {
        self.info_settles_by = Some(Instant::now() + ADDRESSES_SETTLE);
    }

    fn addresses_unsettled(&self) -> bool {
        self.info_settles_by
            .is_some_and(|settled| self.info_read_at.is_none_or(|read_at| read_at <= settled))
    }

    fn look_for_portal(&mut self, network: Option<&str>) {
        let Some(network) = network else { return };
        let now = Instant::now();
        let fresh = self.portal_for.as_deref() == Some(network)
            && self
                .portal_at
                .is_some_and(|at| now.duration_since(at) < portal::RECHECK_AFTER);
        if fresh {
            return;
        }
        if self.portal_for.as_deref() != Some(network) {
            self.portal = None;
        }
        self.portal_for = Some(network.to_string());
        self.portal_at = Some(now);
        let http = Arc::clone(&self.http);
        let answers = self.portal_answers.clone();
        let network = network.to_string();
        task::spawn(async move {
            let captive = portal::check(http).await;
            answers.send((network, captive)).ok();
        });
    }

    async fn portal_answered(&mut self, network: &str, captive: Option<bool>) {
        if self.portal_for.as_deref() == Some(network) {
            self.portal = captive;
            self.publish().await;
        }
    }

    async fn poll_hotspot(&mut self) {
        self.bound = hotspot::bound().await;
        if self.hotspot_on() {
            self.stations = task::spawn_blocking(hotspot::stations)
                .await
                .unwrap_or_default();
        } else {
            self.stations.clear();
        }
    }

    fn hotspot_on(&self) -> bool {
        self.hotspot.shown.get("state").and_then(Value::as_str) == Some("on")
    }

    async fn publish(&mut self) {
        let s = view::read(self.objs.as_ref(), &self.signals);
        let asked = self.hotspot_asked_power();
        let running = hotspot::running(&self.hotspot.shown, asked);
        let summary = match (running, self.hotspot_on()) {
            (false, _) => "Off".to_string(),
            (true, false) if asked.is_some() => "Starting…".to_string(),
            _ => view::hotspot_summary(&self.hotspot.shown, self.stations.len()),
        };
        let (mut main, mut rows) = view::main(&s, self.diag.as_ref(), &summary, &mut self.order);
        self.acting.overlay(&s, &mut main, &mut rows);
        if self.portal == Some(true) && main["current"].is_object() {
            main["portal"] = true.into();
        }
        self.ctx.state("wifi", main);
        self.ctx.list("wifi.networks", rows);
        self.ctx.list("wifi.saved", view::saved(&s));
        let info = if self.info_for == s.connected {
            self.info.clone()
        } else {
            Map::new()
        };
        self.ctx
            .state("wifi.link", view::link(&s, self.diag.as_ref(), &info));
        let on = self.hotspot_on();
        self.ctx.state(
            "wifi.bar",
            view::bar(
                self.objs.as_ref(),
                on,
                self.signal.bars_by_station(),
                self.uplink,
            ),
        );
        self.publish_hotspot(on, running, asked, summary).await;
    }

    async fn publish_hotspot(
        &self,
        on: bool,
        running: bool,
        asked: Option<hotspot::Power>,
        summary: String,
    ) {
        let settings = hotspot::settings().await;
        let pending = if on {
            self.hotspot
                .shown
                .get("pending")
                .cloned()
                .unwrap_or(json!([]))
        } else {
            json!([])
        };
        let name = settings.as_ref().and_then(|s| s.get("name")).cloned();
        self.ctx.state(
            "wifi.hotspot",
            json!({"state": self.hotspot.shown.get("state"), "running": running,
                   "summary": summary, "name": name, "pending": pending, "clients": self.stations.len()}),
        );
        let shown = hotspot::Shown {
            state: &self.hotspot.shown,
            asked,
            settings: settings.as_ref(),
            stations: &self.stations,
            bound: &self.bound,
            summary,
            failed: self.hotspot.failed_since(self.hotspot_failures_from),
        };
        self.ctx.state("hotspot", hotspot::topic(&shown));
    }
}
