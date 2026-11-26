use std::path::Path;

use serde_json::json;

use super::super::super::files::archive::password::{Asked, Prompter};
use super::super::job::Answer;
use super::super::job_row::Job;
use super::Serving;
use crate::mailbox::{Cmd, CmdError};
use crate::module::Ctx;

impl Serving {
    pub(super) fn answer_password(&mut self, cmd: Cmd) {
        let Cmd {
            verb, args, reply, ..
        } = cmd;
        let prompt = args["id"].as_str().unwrap_or_default();
        let prompter = prompter(&self.ctx);
        let Some(job) = self.jobs.iter_mut().find(|job| {
            job.password_prompt
                .as_ref()
                .is_some_and(|(asked, _)| asked == prompt)
        }) else {
            return reply.err(CmdError::not_found(format!("no prompt {prompt}")));
        };
        let text = (verb == "prompt.answer")
            .then(|| args["text"].as_str().map(str::to_string))
            .flatten();
        let canceled = text.is_none();
        let delivered = job
            .control
            .as_ref()
            .is_some_and(|control| control.answer(Answer::Password(text)));
        if canceled || !delivered {
            close_prompt(job, &prompter);
        } else {
            prompter.checking(prompt);
        }
        reply.ok(json!({}));
    }
}

pub(super) fn prompter(ctx: &Ctx) -> Prompter {
    Prompter {
        hub: ctx.hub.clone(),
        owner: ctx.id,
    }
}

pub(super) fn ask_password(job: &mut Job, prompter: &Prompter, archive: &Path) {
    let (open, failed) = match job.password_prompt.take() {
        Some((prompt, failed)) => (Some(prompt), failed + 1),
        None => (None, 0),
    };
    let asked = Asked {
        archive,
        window: job.request.window.as_deref(),
    };
    let prompt = prompter.ask(&asked, open.as_deref(), failed);
    job.password_prompt = Some((prompt, failed));
}

pub(super) fn close_prompt(job: &mut Job, prompter: &Prompter) {
    if let Some((prompt, _)) = job.password_prompt.take() {
        prompter.done(&prompt);
    }
}
