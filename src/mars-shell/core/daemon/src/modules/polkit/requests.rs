use std::collections::VecDeque;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::process::Command;
use tokio::time::Instant;

use super::agent::{AgentError, Begin, Verdict};
use super::helper::{Conversation, HelperPlace, HelperSaid};
use crate::hub::Hub;
use crate::mailbox::{Cmd, CmdError};
use crate::util::requester::Requester;

const PROMPT_KIND: &str = "auth";
const NO_UI_FOR: Duration = Duration::from_secs(10);
const UI_GONE_MID_TALK_FOR: Duration = Duration::from_secs(30);
const NO_MESSAGE: &str = "A program needs your permission to continue.";
const WRONG_PASSWORD: &str = "Incorrect password, try again";
const SUBJECT_PID: &str = "polkit.subject-pid";

struct Request {
    prompt: String,
    cookie: String,
    user: String,
    verdict: Verdict,
    answered: bool,
    failed: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Starting,
    Asking,
    Checking,
}

impl Phase {
    fn name(self) -> &'static str {
        match self {
            Phase::Starting => "starting",
            Phase::Asking => "asking",
            Phase::Checking => "checking",
        }
    }
}

struct Talk {
    conversation: Conversation,
    phase: Phase,
}

pub(super) struct Requests {
    hub: Hub,
    owner: &'static str,
    helper: HelperPlace,
    queue: VecDeque<Request>,
    talk: Option<Talk>,
    ui_here: bool,
    give_up_at: Option<Instant>,
}

impl Requests {
    pub(super) fn new(
        hub: Hub,
        owner: &'static str,
        helper: HelperPlace,
        ui_here: bool,
    ) -> Requests {
        Requests {
            hub,
            owner,
            helper,
            queue: VecDeque::new(),
            talk: None,
            ui_here,
            give_up_at: None,
        }
    }

    #[must_use]
    pub(super) fn give_up_at(&self) -> Option<Instant> {
        self.give_up_at
    }

    pub(super) async fn next_said(&mut self) -> HelperSaid {
        match self.talk.as_mut() {
            Some(talk) => talk.conversation.next_said().await,
            None => std::future::pending().await,
        }
    }

    pub(super) async fn begin(&mut self, begin: Begin) {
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
            return;
        };
        let Some(user) = user_name(uid).await else {
            log::warn!("polkit: no user with uid {uid}");
            refuse(begin.verdict);
            return;
        };
        let program = ["command_line", "program"]
            .iter()
            .find_map(|key| begin.details.get(*key).filter(|value| !value.is_empty()))
            .unwrap_or(&begin.action_id);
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
            "phase": "waiting", "ask": null, "info": null, "error": null,
        });
        let prompt = self.hub.prompt_add(self.owner, PROMPT_KIND, &fields);
        self.queue.push_back(Request {
            prompt,
            cookie: begin.cookie,
            user,
            verdict: begin.verdict,
            answered: false,
            failed: 0,
        });
        self.go_on().await;
    }

    async fn go_on(&mut self) {
        if self.talk.is_some() || self.queue.is_empty() {
            return;
        }
        if !self.ui_here {
            self.give_up_at
                .get_or_insert_with(|| Instant::now() + NO_UI_FOR);
            return;
        }
        self.give_up_at = None;
        while let Some(front) = self.queue.front_mut() {
            front.answered = false;
            match Conversation::open(&self.helper, &front.user, &front.cookie).await {
                Ok(conversation) => {
                    self.talk = Some(Talk {
                        conversation,
                        phase: Phase::Starting,
                    });
                    self.show_phase(Phase::Starting);
                    return;
                }
                Err(error) => {
                    log::warn!("polkit: the helper didn't start: {error}");
                    self.finish_front(Err(AgentError::dismissed()));
                }
            }
        }
    }

    fn show_phase(&mut self, phase: Phase) {
        let Some(front) = self.queue.front() else {
            return;
        };
        if let Some(talk) = self.talk.as_mut() {
            talk.phase = phase;
        }
        self.hub
            .prompt_update(&front.prompt, &json!({"phase": phase.name(), "ask": null}));
    }

    fn update_front(&self, change: &Value) {
        if let Some(front) = self.queue.front() {
            self.hub.prompt_update(&front.prompt, change);
        }
    }

    pub(super) async fn said(&mut self, said: HelperSaid) {
        match said {
            HelperSaid::Asks { text, echo } => {
                if let Some(talk) = self.talk.as_mut() {
                    talk.phase = Phase::Asking;
                }
                self.update_front(&json!({"phase": "asking", "ask": {"text": text, "echo": echo}}));
            }
            HelperSaid::Info(text) => {
                self.update_front(&json!({"info": text.trim(), "error": null}));
            }
            HelperSaid::Error(text) => {
                self.update_front(&json!({"error": text.trim(), "info": null}));
            }
            HelperSaid::Gained => {
                self.talk = None;
                self.finish_front(Ok(()));
                self.go_on().await;
            }
            HelperSaid::NotGained => self.not_gained().await,
        }
    }

    async fn not_gained(&mut self) {
        self.talk = None;
        let Some(front) = self.queue.front_mut() else {
            return;
        };
        if !front.answered {
            self.finish_front(Err(AgentError::dismissed()));
            self.go_on().await;
            return;
        }
        front.failed += 1;
        let failed = front.failed;
        self.update_front(&json!({"error": WRONG_PASSWORD, "info": null, "failed": failed}));
        self.go_on().await;
    }

    pub(super) async fn answer(&mut self, cmd: Cmd) {
        let id = cmd.args["id"].as_str().unwrap_or_default();
        let text = cmd.args["text"].as_str().unwrap_or_default();
        if text.is_empty() {
            return cmd.reply.err(CmdError::bad_request(
                "an empty password is never sent: PAM counts it as a failed login".into(),
            ));
        }
        if text.contains('\n') {
            return cmd
                .reply
                .err(CmdError::bad_request("a password is one line".into()));
        }
        let Some(front) = self.queue.front_mut().filter(|front| front.prompt == id) else {
            return cmd
                .reply
                .err(CmdError::not_found(format!("{id} isn't asking")));
        };
        let Some(talk) = self
            .talk
            .as_mut()
            .filter(|talk| talk.phase == Phase::Asking)
        else {
            return cmd
                .reply
                .err(CmdError::bad_request(format!("{id} isn't asking yet")));
        };
        front.answered = true;
        if let Err(error) = talk.conversation.answer(text).await {
            log::warn!("polkit: the helper went before the answer: {error}");
        }
        talk.phase = Phase::Checking;
        self.update_front(&json!({"phase": "checking", "ask": null, "info": null, "error": null}));
        cmd.reply.ok(json!({}));
    }

    pub(super) async fn cancel_prompt(&mut self, cmd: Cmd) {
        let id = cmd.args["id"].as_str().unwrap_or_default();
        let Some(at) = self.queue.iter().position(|request| request.prompt == id) else {
            return cmd
                .reply
                .err(CmdError::not_found(format!("no prompt {id}")));
        };
        self.dismiss(at).await;
        cmd.reply.ok(json!({}));
    }

    pub(super) async fn cancel_cookie(&mut self, cookie: &str) {
        while let Some(at) = self
            .queue
            .iter()
            .position(|request| request.cookie == cookie)
        {
            self.dismiss(at).await;
        }
    }

    async fn dismiss(&mut self, at: usize) {
        if at == 0 {
            self.talk = None;
        }
        let Some(request) = self.queue.remove(at) else {
            return;
        };
        self.hub.prompt_remove(&request.prompt);
        refuse(request.verdict);
        self.go_on().await;
    }

    pub(super) async fn ui_changed(&mut self, here: bool) {
        if here == self.ui_here {
            return;
        }
        self.ui_here = here;
        if here {
            self.give_up_at = None;
            self.go_on().await;
            return;
        }
        if self.talk.is_some() {
            log::warn!(
                "polkit: the ui went mid-conversation; it is cancelled in {} s unless the ui comes back",
                UI_GONE_MID_TALK_FOR.as_secs()
            );
            self.give_up_at = Some(Instant::now() + UI_GONE_MID_TALK_FOR);
        } else if !self.queue.is_empty() {
            self.give_up_at = Some(Instant::now() + NO_UI_FOR);
        }
    }

    pub(super) fn give_up(&mut self) {
        self.give_up_at = None;
        if self.talk.take().is_some() {
            log::error!(
                "polkit: no ui came back; the conversation is cancelled, which PAM counts as a failed login"
            );
        } else {
            log::warn!("polkit: no ui to ask the password; dismissed before PAM started");
        }
        while let Some(request) = self.queue.pop_front() {
            self.hub.prompt_remove(&request.prompt);
            refuse(request.verdict);
        }
    }

    fn finish_front(&mut self, verdict: Result<(), AgentError>) {
        let Some(request) = self.queue.pop_front() else {
            return;
        };
        self.hub.prompt_remove(&request.prompt);
        if request.verdict.send(verdict).is_err() {
            log::debug!("polkit: polkitd stopped waiting for {}", request.prompt);
        }
    }
}

fn refuse(verdict: Verdict) {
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
