use std::path::{Path, PathBuf};

use serde_json::json;

use crate::hub::Hub;
use crate::mailbox::{CmdError, Reply};

pub(crate) const KIND: &str = "files.archive_password";
const WRONG: &str = "Wrong password, try again";

pub(crate) struct Prompter {
    pub hub: Hub,
    pub owner: &'static str,
}

pub(crate) struct Asked<'a> {
    pub archive: &'a Path,
    pub window: Option<&'a str>,
}

impl Prompter {
    pub(crate) fn ask(&self, asked: &Asked<'_>, prompt: Option<&str>, failed: u64) -> String {
        let error = (failed > 0).then_some(WRONG);
        if let Some(prompt) = prompt {
            self.hub.prompt_update(
                prompt,
                &json!({"phase": "asking", "error": error, "failed": failed}),
            );
            return prompt.to_string();
        }
        let name = asked
            .archive
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        self.hub.prompt_add(
            self.owner,
            KIND,
            &json!({
                "archive": asked.archive.to_string_lossy(),
                "name": name,
                "window": asked.window,
                "phase": "asking",
                "ask": {"text": "Password", "echo": false},
                "error": error,
                "failed": failed,
            }),
        )
    }

    pub(crate) fn checking(&self, prompt: &str) {
        self.hub
            .prompt_update(prompt, &json!({"phase": "checking", "error": null}));
    }

    pub(crate) fn done(&self, prompt: &str) {
        self.hub.prompt_remove(prompt);
    }
}

#[must_use]
pub(crate) fn locked(msg: &str) -> CmdError {
    CmdError::new("encrypted", msg.to_string())
}

pub(crate) struct Waiting {
    pub path: PathBuf,
    pub reply: Reply,
}

struct Asking {
    prompt: String,
    failed: u64,
    waiting: Vec<Waiting>,
}

#[derive(Default)]
pub(super) struct Lock {
    pub password: Option<String>,
    asking: Option<Asking>,
}

impl Lock {
    pub(super) fn ask(&mut self, prompter: &Prompter, archive: &Path, waiting: Option<Waiting>) {
        let wrong = self.password.take().is_some();
        let asking = self.asking.get_or_insert_with(|| Asking {
            prompt: String::new(),
            failed: 0,
            waiting: Vec::new(),
        });
        asking.waiting.extend(waiting);
        if wrong || asking.prompt.is_empty() {
            asking.failed += u64::from(wrong);
            let open = Some(asking.prompt.as_str()).filter(|prompt| !prompt.is_empty());
            let asked = Asked {
                archive,
                window: None,
            };
            asking.prompt = prompter.ask(&asked, open, asking.failed);
        }
    }

    #[must_use]
    pub(super) fn asks_in(&self, prompt: &str) -> bool {
        self.asking
            .as_ref()
            .is_some_and(|asking| asking.prompt == prompt)
    }

    pub(super) fn answered(&mut self, prompter: &Prompter, text: String) -> Vec<Waiting> {
        self.password = Some(text);
        let Some(asking) = &mut self.asking else {
            return Vec::new();
        };
        prompter.checking(&asking.prompt);
        std::mem::take(&mut asking.waiting)
    }

    pub(super) fn unlocked(&mut self, prompter: &Prompter) {
        if self
            .asking
            .as_ref()
            .is_some_and(|asking| asking.waiting.is_empty())
            && let Some(asking) = self.asking.take()
        {
            prompter.done(&asking.prompt);
        }
    }

    pub(super) fn give_up(&mut self, prompter: &Prompter, why: &str) {
        let Some(asking) = self.asking.take() else {
            return;
        };
        prompter.done(&asking.prompt);
        for waiting in asking.waiting {
            waiting.reply.err(locked(why));
        }
    }
}
