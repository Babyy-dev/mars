use std::path::Path;

use serde_json::{Value, json};

use super::super::admission::{Admission, Hung};
use super::super::archive_edits;
use super::super::commands;
use super::super::job::{JobId, JobKind, Phase, Request};
use super::super::job_row::Job;
use super::super::renaming;
use super::{Finished, Serving};
use crate::mailbox::{Cmd, CmdError, Reply};
use crate::util::now_s;
use crate::util::wire_path::wire_path;

impl Serving {
    pub(super) fn admit(&mut self, kind: JobKind, cmd: Cmd) {
        self.admit_asked(cmd, |args| commands::request(kind, args));
    }

    pub(super) fn admit_renaming(&mut self, cmd: Cmd) {
        let plans = self.shown_plans.clone();
        self.admit_asked(cmd, |args| renaming::request(args, &plans));
    }

    fn admit_asked(&mut self, cmd: Cmd, asked: impl FnOnce(&Value) -> Result<Request, CmdError>) {
        let Cmd { args, reply, .. } = cmd;
        match self.ctx.acting().and_then(|()| asked(&args)) {
            Ok(request) => self.check(request, reply, None),
            Err(error) => reply.err(error),
        }
    }

    pub(super) fn check(&mut self, request: Request, reply: Reply, reused: Option<JobId>) {
        match self.stuck.admission(request) {
            Ok(admission) => {
                self.pending.spawn(async move {
                    Finished::Admitted {
                        reply,
                        admitted: Box::new(admission.await),
                        reused,
                    }
                });
            }
            Err(error) => {
                self.readmitted(reused);
                reply.err(error);
            }
        }
    }

    fn readmitted(&mut self, reused: Option<JobId>) {
        if let Some(id) = reused {
            self.readmitting.remove(&id);
        }
    }

    pub(super) fn held_until_answered<T: Send + 'static>(&mut self, hung: Hung<T>) {
        self.stuck.hung(&hung.tops);
        self.pending.spawn(async move {
            let _answered_or_gone = hung.check.await;
            Finished::Unstuck(hung.tops)
        });
    }

    pub(super) fn admitted(&mut self, reply: Reply, admitted: Admission, reused: Option<JobId>) {
        let Admission {
            verdict,
            place,
            request,
            hung,
        } = admitted;
        if let Some(hung) = hung {
            self.held_until_answered(hung);
        }
        self.readmitted(reused);
        let lane = match verdict {
            Ok(lane) => lane,
            Err(error) => return reply.err(error),
        };
        if let Some(id) = reused {
            self.jobs.retain(|job| job.id != id);
            self.withdraw_end_note(id);
        }
        let Some(reply) = self.coalesced(&request, reply) else {
            return;
        };
        let id = reused.unwrap_or_else(|| self.next_id());
        let mut job = Job::new(id, request, lane, now_s());
        job.place = place;
        if reused.is_some() {
            job.undoable = self.taken_undo(id, job.request.window.as_deref());
        }
        let made = archive_edits::new_folder_path(&job.request);
        self.jobs.push(job);
        reply.ok(started(id, made.as_deref()));
    }

    fn coalesced(&mut self, request: &Request, reply: Reply) -> Option<Reply> {
        if request.kind != JobKind::ArchiveEdit {
            return Some(reply);
        }
        let Some(queued) = self
            .jobs
            .iter_mut()
            .find(|job| job.phase == Phase::Queued && archive_edits::joins(&job.request, request))
        else {
            return Some(reply);
        };
        queued.request.edits.extend(request.edits.iter().cloned());
        queued
            .request
            .sources
            .extend(request.sources.iter().cloned());
        let made = archive_edits::new_folder_path(request);
        reply.ok(started(queued.id, made.as_deref()));
        None
    }

    pub(super) fn next_id(&mut self) -> JobId {
        self.last_id += 1;
        JobId(self.last_id)
    }
}

fn started(id: JobId, made: Option<&Path>) -> Value {
    match made {
        Some(path) => json!({"job": id.to_string(), "path": wire_path(path)}),
        None => json!({"job": id.to_string()}),
    }
}
