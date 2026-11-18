use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::accounts::{SignIn, known_app};
use super::bridge::BridgeError;
use super::view::Service;
use super::{Reader, Tag, look};

const SIGN_IN: &str = "sign-in";
const PICK_ONE: &str = "workspace";
const SIGN_IN_TO_THE_APP_FIRST: &str = "zen";
const WAITING: &str = "";
const ASKED_AGAIN_AFTER: Duration = Duration::from_secs(10);

#[derive(Clone, Debug)]
pub(super) struct Workspace {
    id: String,
    name: String,
    domain: String,
    picture: String,
}

#[derive(Default)]
pub(super) struct Choices {
    asked: BTreeSet<String>,
    answered: BTreeMap<String, Vec<Workspace>>,
    again_at: Option<Instant>,
}

impl Choices {
    pub(super) fn next_due(&self) -> Option<Instant> {
        self.again_at
    }
}

fn chooses_a_workspace(service: &Service) -> bool {
    service.state() == SIGN_IN
        && known_app(&service.name).is_some_and(|known| known.signs_in == SignIn::Workspace)
}

fn workspaces_of(answer: Result<Value, BridgeError>) -> Vec<Workspace> {
    let rows = answer.ok().and_then(|v| v.as_array().cloned());
    rows.into_iter()
        .flatten()
        .filter_map(|row| {
            let field = |i: usize| Some(row.get(i)?.as_str()?.to_string());
            Some(Workspace {
                id: field(0)?,
                name: field(1)?,
                domain: field(2)?,
                picture: field(3)?,
            })
        })
        .collect()
}

impl Reader {
    pub(super) fn follow_workspaces(&mut self) {
        let choosing: Vec<String> = self
            .daemons
            .values()
            .filter(|d| chooses_a_workspace(&d.service))
            .map(|d| d.service.name.clone())
            .collect();
        let choices = &mut self.pending.workspaces;
        choices.asked.retain(|name| choosing.contains(name));
        choices.answered.retain(|name, _| choosing.contains(name));
        for name in choosing {
            if self.pending.workspaces.asked.insert(name.clone()) {
                let tag = Tag::Workspaces {
                    service: name.clone(),
                };
                self.ask(&name, "Workspaces", vec![], tag);
            }
        }
    }

    pub(super) fn ask_workspaces_again(&mut self) {
        self.pending.workspaces = Choices::default();
        self.follow_workspaces();
        self.publish_accounts();
    }

    pub(super) fn ask_workspaces_on_show(&mut self) {
        self.pending.workspaces.asked.clear();
        self.follow_workspaces();
    }

    pub(super) fn ask_missing_workspaces(&mut self, now: Instant) {
        let choices = &mut self.pending.workspaces;
        if choices.again_at.is_none_or(|at| at > now) {
            return;
        }
        choices.again_at = None;
        if !self.window_shown {
            return;
        }
        let none_found: Vec<String> = choices
            .answered
            .iter()
            .filter(|(_, found)| found.is_empty())
            .map(|(name, _)| name.clone())
            .collect();
        for name in &none_found {
            choices.asked.remove(name);
        }
        self.follow_workspaces();
    }

    pub(super) fn got_workspaces(&mut self, service: &str, answer: Result<Value, BridgeError>) {
        if !self.pending.workspaces.asked.contains(service) {
            return;
        }
        let found = workspaces_of(answer);
        let choices = &mut self.pending.workspaces;
        if found.is_empty() && self.window_shown && choices.again_at.is_none() {
            choices.again_at = Some(Instant::now() + ASKED_AGAIN_AFTER);
        }
        choices.answered.insert(service.to_string(), found);
        self.publish_accounts();
    }

    pub(super) fn workspace_ask(&self, service: &Service) -> Option<(&'static str, Vec<Value>)> {
        if !chooses_a_workspace(service) {
            return None;
        }
        let Some(workspaces) = self.pending.workspaces.answered.get(&service.name) else {
            return Some((WAITING, Vec::new()));
        };
        if workspaces.is_empty() {
            return Some((SIGN_IN_TO_THE_APP_FIRST, Vec::new()));
        }
        let app = look::app_of(&service.name).name;
        let taken: BTreeSet<String> = self
            .daemons
            .values()
            .filter(|d| d.service.name != service.name && look::app_of(&d.service.name).name == app)
            .map(|d| d.service.account())
            .collect();
        let rows = workspaces
            .iter()
            .map(|w| {
                json!({"id": w.id, "name": w.name, "domain": w.domain, "picture": w.picture,
                       "taken": taken.contains(&w.domain)})
            })
            .collect();
        Some((PICK_ONE, rows))
    }
}
