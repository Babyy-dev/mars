use serde_json::{Value, json};

use super::super::clip;
use super::super::commands;
use super::super::end_note;
use super::super::job::{JobKind, Phase};
use super::super::job_row::{Asks, Job};
use super::making::{Making, making_folder};
use super::rerunning::{being_readmitted, still_sweeping};
use super::{Finished, Serving};
use crate::mailbox::{Cmd, CmdError, Reply};

impl Serving {
    pub(super) fn answer(&mut self, cmd: Cmd) {
        match cmd.verb.as_str() {
            "fileops.copy" => self.admit(JobKind::Copy, cmd),
            "fileops.move" => self.admit(JobKind::Move, cmd),
            "fileops.duplicate" => self.admit(JobKind::Duplicate, cmd),
            "fileops.link" => self.admit(JobKind::Link, cmd),
            "fileops.trash" => self.admit(JobKind::Trash, cmd),
            "fileops.delete" => self.admit(JobKind::Delete, cmd),
            "fileops.restore" => self.admit(JobKind::Restore, cmd),
            "fileops.purge" => self.admit(JobKind::Purge, cmd),
            "fileops.permissions" => self.admit(JobKind::Permissions, cmd),
            "fileops.extract" => self.admit(JobKind::Extract, cmd),
            "fileops.compress" => self.admit(JobKind::Compress, cmd),
            "fileops.rename" => self.admit(JobKind::ArchiveEdit, cmd),
            "fileops.rename_many" => self.admit_renaming(cmd),
            "fileops.new_folder" => self.answer_making(cmd, making_folder),
            "fileops.new_file" => {
                self.answer_making(cmd, |args| Making::Made(commands::new_file(args)));
            }
            "fileops.undo" => self.start_undo(cmd),
            "fileops.continue" => self.continue_job(cmd),
            "fileops.retry" => self.retry_job(cmd),
            "fileops.clip" => self.answer_clip(cmd),
            "fileops.clipped" => self.answer_pasted(cmd),
            "fileops.pause" => self.steer(cmd, Job::pause),
            "fileops.resume" => self.steer(cmd, Job::resume),
            "fileops.cancel" => self.steer(cmd, Job::cancel),
            "fileops.start_now" => self.steer(cmd, |job| job.forced = true),
            "fileops.answer" => self.answer_clashes(cmd),
            "fileops.dismiss" | "fileops.discard" => self.dismiss(cmd),
            "prompt.answer" | "prompt.cancel" => self.answer_password(cmd),
            "fileops.windows_gone" => {
                let answer = self.windows_gone(&cmd.args);
                cmd.reply.send(answer);
            }
            end_note::ANSWERED => {
                self.end_note_answered(&cmd.args);
                cmd.reply.ok(json!({}));
            }
            "topic.open" | "topic.close" => self.follow_clashes(&cmd.verb, &cmd.args),
            verb => {
                let unknown = CmdError::unknown(format!("no command {verb}"));
                cmd.reply.err(unknown);
            }
        }
    }

    fn found(&self, args: &Value, acting: bool) -> Result<usize, CmdError> {
        let id = commands::job_id(args)?;
        if acting {
            self.ctx.acting()?;
        }
        self.jobs
            .iter()
            .position(|job| job.id == id)
            .ok_or_else(|| CmdError::not_found(format!("no job {id}")))
    }

    fn steer(&mut self, cmd: Cmd, act: fn(&mut Job)) {
        let steered = self.found(&cmd.args, false).map(|at| {
            act(&mut self.jobs[at]);
            json!({})
        });
        cmd.reply.send(steered);
    }

    fn answer_clashes(&mut self, cmd: Cmd) {
        let answered = self.found(&cmd.args, true).and_then(|at| {
            self.jobs[at].answer_clashes(&cmd.args)?;
            self.publish_clashes(self.jobs[at].id);
            Ok(json!({}))
        });
        cmd.reply.send(answered);
    }

    fn dismiss(&mut self, cmd: Cmd) {
        let dismissed = self.found(&cmd.args, false).and_then(|at| {
            let job = &self.jobs[at];
            let id = job.id;
            if !job.phase.is_over() {
                return Err(CmdError::bad_request(format!("job {id} hasn't ended")));
            }
            if self.readmitting.contains(&id) {
                return Err(being_readmitted(id));
            }
            if job.sweeping() {
                return Err(still_sweeping());
            }
            self.jobs.remove(at);
            self.withdraw_end_note(id);
            Ok(json!({}))
        });
        cmd.reply.send(dismissed);
    }

    fn windows_gone(&mut self, args: &Value) -> Result<Value, CmdError> {
        let prefix = crate::args::text(args, "prefix")?;
        if prefix.is_empty() {
            return Err(CmdError::bad_request("prefix: not empty".into()));
        }
        let tagged = |job: &&mut Job| {
            !job.phase.is_over()
                && job
                    .request
                    .window
                    .as_deref()
                    .is_some_and(|window| window.starts_with(prefix))
        };
        for job in self.jobs.iter_mut().filter(tagged) {
            job.asks = Asks::Nobody;
            if job.phase == Phase::Asking || job.password_prompt.is_some() {
                job.cancel();
            }
        }
        Ok(json!({}))
    }

    pub(super) fn answer_clip(&mut self, cmd: Cmd) {
        let Cmd { args, reply, .. } = cmd;
        self.pending.spawn(answered_by(clip::offer(args), reply));
    }

    pub(super) fn answer_pasted(&mut self, cmd: Cmd) {
        let Cmd { args, reply, .. } = cmd;
        self.pending.spawn(answered_by(clip::pasted(args), reply));
    }
}

async fn answered_by(
    answering: impl Future<Output = Result<Value, CmdError>> + Send + 'static,
    reply: Reply,
) -> Finished {
    match tokio::spawn(answering).await {
        Ok(answer) => reply.send(answer),
        Err(_) => reply.err(CmdError::new(
            "failed",
            "The shell hit an internal error answering this".into(),
        )),
    }
    Finished::Answered
}
