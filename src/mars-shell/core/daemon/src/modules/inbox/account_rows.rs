use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::process::Command;

use super::accounts::{KNOWN, unit_id};
use super::chats::CONNECTED;
use super::view::Service;
use super::{Ev, Reader, look};
use crate::util::send_if_listening;

pub(super) const ADD_TIMEOUT: Duration = Duration::from_secs(30);
const PAIRING: &str = "pairing";
const PASSWORD: &str = "password";
const LOGGED_OUT: &str = "logged-out";
const NOT_STARTED_IN_TIME: &str = "It didn't start. Try again.";
const FALLBACK_STEPS: [&str; 3] = [
    "Open the app on your phone",
    "Find its linked devices",
    "Point your phone at this code",
];

#[derive(Default)]
pub(super) struct Pending {
    pub adding: HashMap<String, Instant>,
    pub removing: BTreeSet<String>,
    pub failed: BTreeMap<String, String>,
    codes: HashMap<String, (String, Vec<String>)>,
}

impl Pending {
    pub(super) fn next_due(&self) -> Option<Instant> {
        self.adding.values().copied().min()
    }
}

fn binary() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join(".local/bin/mars-inbox")
}

fn steps_of(name: &str) -> Vec<&'static str> {
    KNOWN
        .iter()
        .find(|(_, known, _)| known.eq_ignore_ascii_case(name))
        .map_or_else(|| FALLBACK_STEPS.to_vec(), |(_, _, steps)| steps.to_vec())
}

async fn qr_rows(text: &str) -> Vec<String> {
    let out = Command::new("qrencode")
        .args(["-t", "ASCII", "-m", "0", "-l", "M", "-o", "-", text])
        .output()
        .await
        .ok()
        .filter(|out| out.status.success());
    let Some(out) = out else {
        return Vec::new();
    };
    let ascii = String::from_utf8_lossy(&out.stdout);
    let rows: Vec<String> = ascii
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| line.chars().step_by(2).collect())
        .collect();
    let square = !rows.is_empty() && rows.iter().all(|r| r.chars().count() == rows.len());
    if square { rows } else { Vec::new() }
}

impl Reader {
    pub(super) fn follow_accounts(&mut self) {
        let names: BTreeSet<String> = self.daemons.keys().cloned().collect();
        let units: BTreeSet<String> = names.iter().map(|n| unit_id(n)).collect();
        self.pending.adding.retain(|unit, _| !units.contains(unit));
        self.pending.removing.retain(|name| names.contains(name));
        self.pending.codes.retain(|name, (code, _)| {
            self.daemons
                .get(name)
                .is_some_and(|d| d.service.text("PairingCode") == *code)
        });
        let wanted: Vec<(String, String)> = self
            .daemons
            .values()
            .filter(|d| d.service.state() == PAIRING)
            .map(|d| (d.service.name.clone(), d.service.text("PairingCode")))
            .filter(|(name, code)| {
                !code.is_empty() && self.pending.codes.get(name).is_none_or(|(c, _)| c != code)
            })
            .collect();
        for (name, code) in wanted {
            let tx = self.tx.clone();
            self.ctx.spawn(async move {
                let rows = qr_rows(&code).await;
                send_if_listening(&tx, Ev::Qr { name, code, rows });
            });
        }
    }

    pub(super) fn qr_came(&mut self, name: String, code: String, rows: Vec<String>) {
        let current = self
            .daemons
            .get(&name)
            .is_some_and(|d| d.service.text("PairingCode") == code);
        if current {
            self.pending.codes.insert(name, (code, rows));
            self.publish_accounts();
        }
    }

    pub(super) fn account_done(&mut self, id: &str, name: &str, removing: bool, ok: bool) {
        if !ok {
            if removing {
                self.pending.removing.remove(name);
                self.pending
                    .failed
                    .insert(name.to_string(), super::accounts::NOT_REMOVED.into());
            } else if self.pending.adding.remove(id).is_some() {
                self.pending
                    .failed
                    .insert(id.to_string(), super::accounts::NOT_STARTED.into());
            }
        }
        self.publish_accounts();
    }

    pub(super) fn accounts_tick(&mut self, now: Instant) {
        let late: Vec<String> = self
            .pending
            .adding
            .extract_if(|_, at| *at <= now)
            .map(|(unit, _)| unit)
            .collect();
        for unit in &late {
            self.pending
                .failed
                .insert(unit.clone(), NOT_STARTED_IN_TIME.into());
        }
        if !late.is_empty() {
            self.publish_accounts();
        }
    }

    pub(super) fn publish_accounts(&self) {
        let services = self.services();
        let state = if binary().exists() {
            let here: BTreeSet<String> = services.iter().map(|s| s.name.to_lowercase()).collect();
            json!({"installed": true,
                   "accounts": services.iter().map(|s| self.account_row(s)).collect::<Vec<_>>(),
                   "addable": KNOWN.iter()
                       .filter(|(_, name, _)| !here.contains(&name.to_lowercase()))
                       .map(|(unit, name, _)| self.addable_row(unit, name))
                       .collect::<Vec<_>>()})
        } else {
            json!({"installed": false, "accounts": [], "addable": []})
        };
        self.ctx.state("inbox.accounts", state);
    }

    fn addable_row(&self, unit: &str, name: &str) -> Value {
        let app = look::app_of(name);
        let why = self.pending.failed.get(unit);
        let adding = self.pending.adding.contains_key(unit);
        let sub = match (adding, why) {
            (true, _) => "Starting…",
            (false, Some(why)) => why,
            (false, None) => "Link it with the app on your phone",
        };
        json!({"unit": unit, "name": name, "glyph": app.glyph, "tint": app.tint, "sub": sub,
               "adding": adding, "error": !adding && why.is_some()})
    }

    fn account_row(&self, service: &Service) -> Value {
        let name = &service.name;
        let unit = unit_id(name);
        let app = look::app_of(name);
        let state = service.state();
        let code = service.text("PairingCode");
        let removing = self.pending.removing.contains(name);
        let (dot, word) = if removing {
            ("", "Removing…")
        } else {
            match state.as_str() {
                CONNECTED => ("on", "Connected"),
                PAIRING if code.is_empty() => ("", "Getting a code…"),
                PAIRING => ("attention", "Waiting for a scan"),
                PASSWORD => ("attention", "Needs its password"),
                LOGGED_OUT => ("alert", "Signed out"),
                _ => ("", "Connecting…"),
            }
        };
        let account = service.account();
        let why = self
            .pending
            .failed
            .get(name)
            .or_else(|| self.pending.failed.get(&unit));
        let waiting = state == PAIRING || state == PASSWORD;
        let sub = match (why, account.is_empty(), state.as_str()) {
            (Some(why), _, _) => why.clone(),
            (None, false, _) => account.clone(),
            (None, true, CONNECTED) => "Linked".into(),
            (None, true, LOGGED_OUT) => "Signed out by your phone".into(),
            _ => "Not linked yet".into(),
        };
        let trail = if removing {
            ""
        } else if state == CONNECTED || (!account.is_empty() && !waiting && state != LOGGED_OUT) {
            "Remove…"
        } else if (!waiting && state != LOGGED_OUT) || (state == PAIRING && code.is_empty()) {
            "Cancel"
        } else {
            ""
        };
        let ask = match (removing, state.as_str(), code.is_empty()) {
            (true, _, _) => "",
            (_, PAIRING, false) => "scan",
            (_, PASSWORD, _) => "password",
            (_, LOGGED_OUT, _) => "signed_out",
            _ => "",
        };
        let qr = self
            .pending
            .codes
            .get(name)
            .filter(|(known, _)| *known == code)
            .map(|(_, rows)| rows.clone())
            .unwrap_or_default();
        json!({"name": name, "unit": unit, "glyph": app.glyph, "tint": app.tint, "sub": sub,
               "sub_error": why.is_some(), "dot": dot, "word": word, "trail": trail, "ask": ask,
               "state": state, "qr": qr, "steps": steps_of(name),
               "hint": if state == PASSWORD { code } else { String::new() }})
    }
}
