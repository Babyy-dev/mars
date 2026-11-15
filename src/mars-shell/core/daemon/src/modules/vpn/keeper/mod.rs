use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{Map, Value};

use super::model::{self, Files};
use super::state_file::Changes;
use super::tunnel::{Started, VpnError};

const GRACE: Duration = Duration::from_secs(25);
const TICK_ON: Duration = Duration::from_secs(10);
const TICK_VERIFY: Duration = Duration::from_secs(3);
const RETRY_MIN: Duration = Duration::from_secs(10);
const RETRY_MAX: Duration = Duration::from_mins(5);
const STALL_AFTER: Duration = Duration::from_secs(75);
const SILENT_RESTART: Duration = Duration::from_secs(45);
const RECHECK_ROUTES: Duration = Duration::from_secs(3);
const LINKS_SETTLE: Duration = Duration::from_millis(400);
const NETWORK_SETTLE: Duration = Duration::from_millis(800);
const SETTLED_MARGIN: Duration = Duration::from_millis(500);
const RETRY_AT_LEAST: Duration = Duration::from_secs(1);
const STALLED_PACKETS_SENT: i64 = 10;

pub(super) const ICON: &str = "network-vpn-symbolic";
pub(super) const ICON_DISCONNECTED: &str = "network-vpn-disconnected-symbolic";
pub(super) const ICON_ACQUIRING: &str = "network-vpn-acquiring-symbolic";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Urgency {
    Normal,
    Critical,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Traffic {
    pub received: i64,
    pub sent: i64,
}

pub(super) trait Network {
    fn mono(&self) -> f64;
    fn now(&self) -> f64;
    fn files(&mut self) -> Files;
    fn current_wifi(&mut self) -> Option<String>;
    fn save_state(&mut self, changes: Changes);
    fn connect(&mut self, name: &str, started: Started) -> Result<(), VpnError>;
    fn connect_to(&mut self, key: &str, started: Started) -> Result<(), VpnError>;
    fn disconnect(&mut self) -> Result<(), VpnError>;
    fn restart(&mut self, name: &str) -> Result<(), VpnError>;
    fn wg_error(&mut self, name: &str, fallback: VpnError) -> VpnError;
    fn raise_killswitch(&mut self, name: &str);
    fn lower_killswitches(&mut self);
    fn bypassed(&mut self, name: &str) -> bool;
    fn traffic(&mut self, name: &str) -> Traffic;
    fn notify(&mut self, title: &str, body: &str, icon: &str, urgency: Urgency);
    fn log(&mut self, msg: &str);
}

mod live_checks;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Job {
    Start,
    Check,
    Network,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Routes {
    Settled,
    Check,
    Suspect,
}

#[derive(Clone, Debug)]
struct Counters {
    name: String,
    since: f64,
    traffic: Traffic,
}

pub(super) struct Keeper {
    due: BTreeMap<Job, f64>,
    ssid: Option<String>,
    up: Option<String>,
    dropped_at: Option<f64>,
    retry_at: f64,
    backoff: Duration,
    counters: Option<Counters>,
    silent_told: bool,
    routes: Routes,
    exit_lookup_wanted: bool,
}

fn text<'s>(state: &'s Map<String, Value>, key: &str) -> Option<&'s str> {
    state
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

fn number(state: &Map<String, Value>, key: &str, missing: f64) -> f64 {
    state
        .get(key)
        .map_or(missing, |v| v.as_f64().unwrap_or(0.0))
}

struct Seen<'files> {
    state: &'files Map<String, Value>,
    profiles: &'files [model::Profile],
    now: f64,
}

impl Seen<'_> {
    fn since_changed(&self) -> f64 {
        self.now - number(self.state, "changed", 0.0)
    }

    fn settling(&self) -> bool {
        self.since_changed() < GRACE.as_secs_f64()
    }
}

fn intention(w: &mut dyn Network, seen: &Seen, tunnel: Option<&str>) -> Option<String> {
    let now = seen.now;
    let mut intended = text(seen.state, "profile").map(String::from);
    let removed = intended
        .as_deref()
        .is_some_and(|i| !seen.profiles.iter().any(|p| p.name == i));
    if removed {
        w.save_state(vec![
            ("profile", Value::Null),
            ("auto_on", Value::Null),
            ("changed", now.into()),
        ]);
        intended = None;
    }
    if let Some(name) = tunnel.filter(|n| intended.as_deref() != Some(*n))
        && !seen.settling()
    {
        w.save_state(vec![
            ("profile", name.into()),
            ("last", name.into()),
            ("up_since", now.into()),
            ("changed", now.into()),
        ]);
        intended = Some(name.to_string());
    }
    intended
}

fn restarted(w: &mut dyn Network, name: &str) -> bool {
    match w.restart(name) {
        Ok(()) => true,
        Err(e) => {
            let why = w.wg_error(name, e);
            w.log(&format!("restarting {name}: {why}"));
            false
        }
    }
}

impl Keeper {
    pub(super) fn new(mono: f64, ssid: Option<String>) -> Keeper {
        Keeper {
            due: BTreeMap::from([(Job::Start, mono)]),
            ssid,
            up: None,
            dropped_at: None,
            retry_at: 0.0,
            backoff: RETRY_MIN,
            counters: None,
            silent_told: false,
            routes: Routes::Check,
            exit_lookup_wanted: false,
        }
    }

    pub(super) fn later(&mut self, job: Job, mono: f64, delay: Duration) {
        let at = mono + delay.as_secs_f64();
        let due = self.due.entry(job).or_insert(at);
        *due = due.min(at);
    }

    pub(super) fn links_changed(&mut self, mono: f64) {
        if self.routes == Routes::Settled {
            self.routes = Routes::Check;
        }
        self.later(Job::Check, mono, LINKS_SETTLE);
    }

    pub(super) fn wifi_changed(&mut self, mono: f64) {
        self.later(Job::Network, mono, NETWORK_SETTLE);
    }

    pub(super) fn next_due(&self) -> Option<f64> {
        self.due.values().copied().reduce(f64::min)
    }

    pub(super) fn take_exit_lookup(&mut self) -> bool {
        std::mem::take(&mut self.exit_lookup_wanted)
    }

    pub(super) fn run_due(&mut self, w: &mut dyn Network) {
        let mono = w.mono();
        let ready: Vec<Job> = self
            .due
            .iter()
            .filter(|(_, at)| **at <= mono)
            .map(|(job, _)| *job)
            .collect();
        for job in ready {
            self.due.remove(&job);
            match job {
                Job::Start => self.start(w),
                Job::Check => self.check(w),
                Job::Network => self.network(w),
            }
        }
    }

    fn retry_later(&mut self, now: f64) {
        self.retry_at = now + self.backoff.as_secs_f64();
        self.backoff = (self.backoff * 2).min(RETRY_MAX);
    }

    fn start(&mut self, w: &mut dyn Network) {
        let files = w.files();
        self.up = files.tunnel().map(|t| t.name.clone());
        if let Some(intended) = text(&files.state, "profile") {
            if self.up.is_none() {
                let started = if model::truthy(files.state.get("auto_on")) {
                    Started::ForUntrustedNetwork
                } else {
                    Started::ByHand
                };
                if let Err(e) = w.connect(intended, started) {
                    w.log(&format!("reconnecting {intended}: {e}"));
                }
                self.up = w.files().tunnel().map(|t| t.name.clone());
            }
        } else {
            let ssid = self.ssid.clone();
            self.on_network(w, ssid.as_deref());
        }
        self.exit_lookup_wanted = true;
        self.check(w);
    }

    fn network(&mut self, w: &mut dyn Network) {
        let Some(ssid) = w.current_wifi() else { return };
        if self.ssid.as_deref() == Some(ssid.as_str()) {
            return;
        }
        self.ssid = Some(ssid.clone());
        self.on_network(w, Some(&ssid));
        self.exit_lookup_wanted = true;
        self.check(w);
    }

    fn on_network(&mut self, w: &mut dyn Network, ssid: Option<&str>) {
        let files = w.files();
        let state = &files.state;
        let auto = state.get("auto").is_none_or(|v| model::truthy(Some(v)));
        let Some(ssid) = ssid.filter(|s| !s.is_empty() && auto) else {
            return;
        };
        let trusted = model::trusted(&files).iter().any(|t| t == ssid);
        let intended = text(state, "profile");
        if !trusted && intended.is_none() {
            let profiles = files.profiles();
            let Some(key) = files.target(&profiles) else {
                return;
            };
            w.log(&format!("{ssid} isn't trusted; connecting to {key}"));
            let outcome = w.connect_to(&key, Started::ForUntrustedNetwork);
            self.up = w.files().tunnel().map(|t| t.name.clone());
            if let Err(e) = outcome {
                let body = format!("{ssid} isn't trusted, but: {e}");
                w.notify(
                    "VPN didn't turn on",
                    &body,
                    ICON_DISCONNECTED,
                    Urgency::Critical,
                );
            } else {
                let title = model::key_title(&profiles, Some(&key)).unwrap_or_default();
                let body = format!("{ssid} isn't a trusted network · {title}");
                w.notify("VPN on", &body, ICON, Urgency::Normal);
            }
        } else if let (true, Some(intended)) = (trusted, intended)
            && model::truthy(state.get("auto_on"))
        {
            w.log(&format!(
                "{ssid} is trusted and {intended} was turned on for an untrusted network; disconnecting"
            ));
            if let Err(e) = w.disconnect() {
                w.log(&format!("disconnecting: {e}"));
            }
            self.up = None;
            let body = format!("{ssid} is trusted");
            w.notify("VPN off", &body, ICON_DISCONNECTED, Urgency::Normal);
        }
    }

    fn check(&mut self, w: &mut dyn Network) {
        let mono = w.mono();
        let files = w.files();
        let profiles = files.profiles();
        let seen = Seen {
            state: &files.state,
            profiles: &profiles,
            now: w.now(),
        };
        let name = files.tunnel().map(|t| t.name.clone());
        let intended = intention(w, &seen, name.as_deref());
        if name != self.up {
            self.tunnel_changed(w, name.as_deref(), &profiles);
        }
        match (intended.as_deref(), name.as_deref()) {
            (Some(_), None) if seen.settling() => {
                let settled_in = GRACE.as_secs_f64() - seen.since_changed();
                let wait = Duration::from_secs_f64(settled_in.max(0.0)) + SETTLED_MARGIN;
                self.later(Job::Check, mono, wait);
            }
            (Some(intended), None) => {
                self.on_dropped(w, intended, &seen);
                let wait = (self.retry_at - seen.now).max(RETRY_AT_LEAST.as_secs_f64());
                self.later(Job::Check, mono, Duration::from_secs_f64(wait));
            }
            (Some(_), Some(name)) => {
                if self.routes != Routes::Settled {
                    self.check_routes(w, name, &seen);
                }
                let tick = if self.check_stall(w, name, &seen) {
                    TICK_ON
                } else {
                    TICK_VERIFY
                };
                self.later(Job::Check, mono, tick);
            }
            (None, _) => {
                self.dropped_at = None;
                if !seen.settling() && w.files().killswitch.is_some() {
                    w.lower_killswitches();
                }
            }
        }
    }

    fn tunnel_changed(
        &mut self,
        w: &mut dyn Network,
        name: Option<&str>,
        profiles: &[model::Profile],
    ) {
        self.up = name.map(String::from);
        self.counters = None;
        self.silent_told = false;
        if let Some(name) = name {
            if self.dropped_at.is_some() {
                let back = model::describe(profiles, Some(name));
                w.notify("VPN back", &back, ICON, Urgency::Normal);
            }
            self.dropped_at = None;
            self.backoff = RETRY_MIN;
            self.retry_at = 0.0;
        }
        self.exit_lookup_wanted = true;
    }

    fn on_dropped(&mut self, w: &mut dyn Network, intended: &str, seen: &Seen) {
        let now = seen.now;
        let killswitch = model::truthy(seen.state.get("killswitch"));
        let place = model::describe(seen.profiles, Some(intended));
        if self.dropped_at.is_none() {
            self.dropped_at = Some(now);
            let body = if killswitch {
                format!("Internet is blocked until {place} is back. Reconnecting…")
            } else {
                format!("You're not protected until {place} is back. Reconnecting…")
            };
            w.notify(
                "VPN disconnected",
                &body,
                ICON_DISCONNECTED,
                Urgency::Critical,
            );
        }
        if killswitch && w.files().killswitch.as_deref() != Some(intended) {
            w.raise_killswitch(intended);
        }
        if now < self.retry_at {
            return;
        }
        if restarted(w, intended) {
            w.save_state(vec![("up_since", now.into())]);
            if killswitch {
                w.raise_killswitch(intended);
            }
        }
        self.retry_later(now);
    }
}
