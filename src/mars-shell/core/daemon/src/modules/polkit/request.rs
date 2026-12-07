use serde_json::json;
use tokio::process::Command;

use super::agent::{AgentError, Begin, Verdict};
use crate::hub::Hub;
use crate::util::requester::Requester;

const PROMPT_KIND: &str = "auth";
const NO_MESSAGE: &str = "A program needs your permission to continue.";
const SUBJECT_PID: &str = "polkit.subject-pid";

pub(super) struct Request {
    pub(super) prompt: String,
    pub(super) cookie: String,
    pub(super) user: String,
    pub(super) verdict: Verdict,
    pub(super) answered: bool,
    pub(super) failed: u32,
    pub(super) may_touch: bool,
    pub(super) mine: bool,
}

impl Request {
    pub(super) async fn shown(begin: Begin, hub: &Hub, owner: &'static str) -> Option<Request> {
        let mine = rustix::process::getuid().as_raw();
        let chosen = begin
            .user_ids
            .iter()
            .find(|&&uid| uid == mine)
            .or_else(|| begin.user_ids.first())
            .copied();
        let Some(uid) = chosen else {
            log::warn!(
                "polkit: {} asks for no user it can authenticate",
                begin.action_id
            );
            refuse(begin.verdict);
            return None;
        };
        let Some(user) = user_name(uid).await else {
            log::warn!("polkit: no user with uid {uid}");
            refuse(begin.verdict);
            return None;
        };
        let program = ["command_line", "program"]
            .iter()
            .find_map(|key| begin.details.get(*key).filter(|value| !value.is_empty()));
        let message = if begin.message.is_empty() {
            NO_MESSAGE
        } else {
            &begin.message
        };
        let requester = match begin
            .details
            .get(SUBJECT_PID)
            .and_then(|pid| pid.parse().ok())
        {
            Some(pid) => Requester::of(pid).await,
            None => None,
        };
        let fields = json!({
            "message": message, "program": program, "user": user,
            "action": begin.action_id,
            "requester": requester.as_ref().map(Requester::to_json),
            "as_other": (uid != mine).then_some(&user),
            "phase": "waiting", "ask": null, "touch": null, "info": null, "error": null,
        });
        let prompt = hub.prompt_add(owner, PROMPT_KIND, &fields);
        Some(Request {
            prompt,
            cookie: begin.cookie,
            user,
            verdict: begin.verdict,
            answered: false,
            failed: 0,
            may_touch: uid == mine,
            mine: uid == mine,
        })
    }
}

pub(super) fn refuse(verdict: Verdict) {
    if verdict.send(Err(AgentError::dismissed())).is_err() {
        log::debug!("polkit: polkitd stopped waiting");
    }
}

async fn user_name(uid: u32) -> Option<String> {
    let found = Command::new("getent")
        .args(["passwd", &uid.to_string()])
        .output()
        .await
        .ok()
        .filter(|output| output.status.success())?;
    let entry = String::from_utf8_lossy(&found.stdout);
    entry
        .split(':')
        .next()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(String::from)
}
