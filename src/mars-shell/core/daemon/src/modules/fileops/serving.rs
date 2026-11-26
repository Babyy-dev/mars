use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::task::JoinSet;
use tokio::time::Instant;

use super::super::files::archive::password::{Asked, Prompter};
use super::super::files::archive::unlocked::Unlocked;
use super::admission::{self, Admission, Hung, StuckTops};
use super::archive_edits;
use super::clash_list::{self, TOPIC_FAMILY};
use super::clip;
use super::commands;
use super::end_note;
use super::helped_job::{self, Bridge};
use super::job::{
    Answer, ClashAnswer, Halt, JobId, JobKind, Phase, Problem, ProblemCode, Request, Settled,
};
use super::job_row::{Asks, Control, Job};
use super::journal::{self, CutOff};
use super::lane::{self, Waiting};
use super::progress::Progress;
use super::summary;
use super::undo::{UndoBook, UndoPlan, Undoable};
use super::work::{Controls, End, Note, Work};
use super::worker;
use super::{SUMMARY, TOPIC};
use crate::mailbox::{Cmd, CmdError, Reply};
use crate::module::Ctx;
use crate::util::arrivals::ArrivalBoard;
use crate::util::jobs::{PauseGate, StopOnDrop};
use crate::util::trash_news::TrashNews;
use crate::util::wire_path::wire_path;
use crate::util::{now_s, sleep_until};

const TICK: Duration = Duration::from_millis(250);
const FORGET_AFTER: Duration = Duration::from_mins(10);

enum Making {
    Edit(Request),
    Made(Result<commands::Made, CmdError>),
}

enum Finished {
    Admitted {
        reply: Reply,
        admitted: Box<Admission>,
        reused: Option<JobId>,
    },
    Answered,
    Unstuck(Vec<PathBuf>),
    Swept {
        id: JobId,
        problems: Vec<Problem>,
    },
    Edit {
        reply: Reply,
        request: Box<Request>,
    },
    Made {
        reply: Reply,
        made: Result<commands::Made, CmdError>,
        hung: Option<Box<Hung<Making>>>,
    },
}

pub(super) struct Serving {
    ctx: Ctx,
    jobs: Vec<Job>,
    last_id: u64,
    notes: UnboundedSender<(JobId, Note)>,
    noted: UnboundedReceiver<(JobId, Note)>,
    pending: JoinSet<Finished>,
    tick_at: Option<Instant>,
    arrivals: ArrivalBoard,
    trash_news: TrashNews,
    unlocked: Unlocked,
    undo: UndoBook,
    stuck: StuckTops,
    journal_folder: PathBuf,
    readmitting: HashSet<JobId>,
    clash_lists: HashSet<String>,
}

impl Serving {
    #[must_use]
    pub(super) fn new(
        ctx: Ctx,
        arrivals: ArrivalBoard,
        unlocked: Unlocked,
        trash_news: TrashNews,
    ) -> Serving {
        let (notes, noted) = tokio::sync::mpsc::unbounded_channel();
        Serving {
            ctx,
            jobs: Vec::new(),
            last_id: 0,
            notes,
            noted,
            pending: JoinSet::new(),
            tick_at: None,
            arrivals,
            unlocked,
            trash_news,
            undo: UndoBook::default(),
            stuck: StuckTops::default(),
            journal_folder: journal::folder(),
            readmitting: HashSet::new(),
            clash_lists: HashSet::new(),
        }
    }

    pub(super) async fn run(mut self) -> anyhow::Result<()> {
        let folder = self.journal_folder.clone();
        let cut_off = tokio::task::spawn_blocking(move || journal::cut_off_jobs(&folder)).await?;
        for cut in &cut_off {
            let folders = cut.parts_on_mounts.clone();
            if !folders.is_empty() {
                let (id, journal) = (cut.id, cut.journal.clone());
                self.pending.spawn(async move {
                    let sweep = helped_job::remove_parts(id, folders.clone());
                    let swept = helped_job::swept_safely(folders, sweep).await;
                    if swept.answered {
                        tokio::fs::remove_file(journal).await.ok();
                    }
                    Finished::Swept {
                        id,
                        problems: swept.problems,
                    }
                });
            }
        }
        self.interrupted(cut_off);
        self.publish();
        loop {
            let forget_at = self.forget_at();
            let shown_on_the_tick = tokio::select! {
                cmd = self.ctx.cmd() => {
                    self.answer(cmd);
                    false
                }
                Some((job, note)) = self.noted.recv() => self.note(job, note),
                Some(done) = self.pending.join_next(), if !self.pending.is_empty() => {
                    match done {
                        Ok(finished) => self.finished(finished),
                        Err(error) => log::error!("a fileops task ended early: {error}"),
                    }
                    false
                }
                () = sleep_until(self.tick_at) => {
                    self.tick();
                    false
                }
                () = sleep_until(forget_at) => {
                    self.forget();
                    false
                }
            };
            if shown_on_the_tick && self.tick_at.is_some() {
                continue;
            }
            self.start_ready();
            self.keep_undo();
            self.publish();
            self.settle_tick();
        }
    }

    fn answer(&mut self, cmd: Cmd) {
        let kind = match cmd.verb.as_str() {
            "fileops.copy" => JobKind::Copy,
            "fileops.move" => JobKind::Move,
            "fileops.duplicate" => JobKind::Duplicate,
            "fileops.link" => JobKind::Link,
            "fileops.trash" => JobKind::Trash,
            "fileops.delete" => JobKind::Delete,
            "fileops.restore" => JobKind::Restore,
            "fileops.purge" => JobKind::Purge,
            "fileops.permissions" => JobKind::Permissions,
            "fileops.extract" => JobKind::Extract,
            "fileops.rename" => JobKind::ArchiveEdit,
            "fileops.new_folder" => return self.answer_making(cmd, making_folder),
            "fileops.new_file" => {
                return self.answer_making(cmd, |args| Making::Made(commands::new_file(args)));
            }
            "fileops.undo" => return self.start_undo(cmd),
            "fileops.continue" => return self.continue_job(cmd),
            "fileops.retry" => return self.retry_job(cmd),
            "fileops.clip" => return self.answer_clip(cmd),
            "fileops.clipped" => return self.answer_pasted(cmd),
            "prompt.answer" | "prompt.cancel" => return self.answer_password(cmd),
            "fileops.windows_gone" => return cmd.reply.send(self.windows_gone(&cmd.args)),
            end_note::ANSWERED => {
                self.end_note_answered(&cmd.args);
                return cmd.reply.ok(json!({}));
            }
            "topic.open" | "topic.close" => return self.follow_clashes(&cmd.verb, &cmd.args),
            _ => {
                let Cmd {
                    verb, args, reply, ..
                } = cmd;
                return reply.send(self.steer(&verb, &args));
            }
        };
        self.admit(kind, cmd);
    }

    fn answer_making(&mut self, cmd: Cmd, make: fn(&Value) -> Making) {
        if let Err(error) = self.ctx.acting() {
            return cmd.reply.err(error);
        }
        let Cmd { args, reply, .. } = cmd;
        let places = commands::making_places(&args);
        if self.stuck.waits_on(&places) {
            return reply.err(admission::no_answer());
        }
        self.pending.spawn(async move {
            let making = tokio::task::spawn_blocking(move || make(&args));
            let (made, hung) = match admission::answered_unless_stalled(making, &places).await {
                Ok(Ok(Making::Edit(request))) => {
                    return Finished::Edit {
                        reply,
                        request: Box::new(request),
                    };
                }
                Ok(Ok(Making::Made(made))) => (made, None),
                Ok(Err(_)) => (
                    Err(CmdError::new(
                        "failed",
                        "It couldn't be made: the shell hit an internal error".into(),
                    )),
                    None,
                ),
                Err(hung) => (Err(admission::no_answer()), Some(Box::new(hung))),
            };
            Finished::Made { reply, made, hung }
        });
    }

    fn answer_clip(&mut self, cmd: Cmd) {
        let Cmd { args, reply, .. } = cmd;
        self.pending.spawn(answered_by(clip::offer(args), reply));
    }

    fn answer_pasted(&mut self, cmd: Cmd) {
        let Cmd { args, reply, .. } = cmd;
        self.pending.spawn(answered_by(clip::pasted(args), reply));
    }

    fn admit(&mut self, kind: JobKind, cmd: Cmd) {
        let Cmd { args, reply, .. } = cmd;
        match self
            .ctx
            .acting()
            .and_then(|()| commands::request(kind, &args))
        {
            Ok(request) => self.check(request, reply, None),
            Err(error) => reply.err(error),
        }
    }

    fn check(&mut self, request: Request, reply: Reply, reused: Option<JobId>) {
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

    fn held_until_answered<T: Send + 'static>(&mut self, hung: Hung<T>) {
        self.stuck.hung(&hung.tops);
        self.pending.spawn(async move {
            let _answered_or_gone = hung.check.await;
            Finished::Unstuck(hung.tops)
        });
    }

    fn finished(&mut self, finished: Finished) {
        if let Finished::Edit { reply, request } = finished {
            return self.check(*request, reply, None);
        }
        if let Finished::Made { reply, made, hung } = finished {
            if let Some(hung) = hung {
                self.held_until_answered(*hung);
            }
            return self.answer_made(reply, made);
        }
        if let Finished::Unstuck(tops) = finished {
            return self.stuck.answered(&tops);
        }
        if let Finished::Swept { id, problems } = finished {
            if let Some(job) = self.jobs.iter_mut().find(|job| job.id == id) {
                job.unswept.clear();
                job.problems.extend(problems);
            }
            return;
        }
        let Finished::Admitted {
            reply,
            admitted,
            reused,
        } = finished
        else {
            return;
        };
        let Admission {
            verdict,
            place,
            request,
            hung,
        } = *admitted;
        if let Some(hung) = hung {
            self.held_until_answered(hung);
        }
        self.readmitted(reused);
        match verdict {
            Ok(lane) => {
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
            Err(error) => reply.err(error),
        }
    }

    fn answer_made(&mut self, reply: Reply, made: Result<commands::Made, CmdError>) {
        match made {
            Ok(made) => {
                let token = made.item.clone().and_then(|item| {
                    let plan = UndoPlan {
                        undoes: None,
                        items: vec![item],
                    };
                    self.undo
                        .keep_standalone(made.window.clone(), plan, Instant::now())
                });
                reply.ok(made.reply(token.as_deref()));
            }
            Err(error) => reply.err(error),
        }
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

    fn next_id(&mut self) -> JobId {
        self.last_id += 1;
        JobId(self.last_id)
    }

    fn interrupted(&mut self, cut_off: Vec<CutOff>) {
        let now = Instant::now().into_std();
        for cut in cut_off {
            self.last_id = self.last_id.max(cut.id.0);
            let Ok(kind) = cut.kind.parse::<JobKind>() else {
                continue;
            };
            let request = Request {
                kind,
                sources: cut.sources,
                into: cut.into,
                window: cut.window,
                on_clash: None,
                retrying: false,
                trashed: Vec::new(),
                permissions: None,
                edits: Vec::new(),
                partly_landed: cut.partly_landed,
            };
            let mut job = Job::new(cut.id, request, None, cut.started);
            job.settled = cut
                .finished
                .into_iter()
                .map(|source| {
                    let settled = Settled {
                        source: source.clone(),
                        troubled: false,
                        landed: None,
                    };
                    (source, settled)
                })
                .collect();
            job.unswept = cut.parts_on_mounts;
            job.phase = Phase::Interrupted;
            job.problems = cut.problems;
            job.ended = Some(now_s());
            job.ended_at = Some(now);
            self.jobs.push(job);
        }
    }

    fn start_undo(&mut self, cmd: Cmd) {
        let Cmd { args, reply, .. } = cmd;
        let window = crate::args::optional_text(&args, "window").ok().flatten();
        let plan = self.ctx.acting().and_then(|()| {
            let now = Instant::now();
            let token = match crate::args::optional_text(&args, "undo")? {
                Some(token) => Some(token),
                None => window.and_then(|window| self.undo.latest_of(window, now)),
            };
            let token = token.map(str::to_string);
            token
                .and_then(|token| self.undo.take(&token, window, now))
                .ok_or_else(|| CmdError::not_found("There is nothing to undo".into()))
        });
        match plan {
            Ok(plan) => {
                let id = self.next_id();
                let request = Request {
                    kind: JobKind::Undo,
                    sources: plan
                        .items
                        .iter()
                        .map(|item| item.shown_path().to_path_buf())
                        .collect(),
                    into: plan
                        .items
                        .first()
                        .and_then(|item| item.returns_to().parent())
                        .map(PathBuf::from),
                    window: window.map(str::to_string),
                    on_clash: None,
                    retrying: false,
                    trashed: Vec::new(),
                    permissions: None,
                    edits: Vec::new(),
                    partly_landed: Vec::new(),
                };
                let mut job = Job::new(id, request, None, now_s());
                job.undoing = Some(plan);
                self.jobs.push(job);
                reply.ok(json!({"job": id.to_string()}));
            }
            Err(error) => reply.err(error),
        }
    }

    fn keep_undo(&mut self) {
        let now = Instant::now();
        for job in self.jobs.iter_mut().filter(|job| job.phase.is_over()) {
            if job.undoable.is_empty() {
                continue;
            }
            let undoes = Some(job.request.kind);
            let (forever, items): (Vec<_>, Vec<_>) = std::mem::take(&mut job.undoable)
                .into_iter()
                .partition(Undoable::deletes_for_good);
            let owner = job.request.window.clone();
            let latest = owner.clone().filter(|_| job.request.kind != JobKind::Undo);
            self.undo
                .keep(job.id, latest, UndoPlan { undoes, items }, now);
            let forever = UndoPlan {
                undoes,
                items: forever,
            };
            self.undo.keep(job.id, owner, forever, now);
        }
    }

    fn continue_job(&mut self, cmd: Cmd) {
        let Cmd { args, reply, .. } = cmd;
        let found = self.ctx.acting().and_then(|()| {
            let id = commands::job_id(&args)?;
            let at = self
                .jobs
                .iter()
                .position(|job| job.id == id && job.phase == Phase::Interrupted)
                .ok_or_else(|| CmdError::not_found(format!("no interrupted job {id}")))?;
            if !self.jobs[at].request.kind.continues_after_a_restart() {
                return Err(CmdError::bad_request(format!(
                    "job {id} can't be continued after a restart"
                )));
            }
            if self.jobs[at].sweeping() {
                return Err(still_sweeping());
            }
            if !self.jobs[at].can_continue() {
                return Err(CmdError::bad_request(format!(
                    "job {id} has nothing left to continue"
                )));
            }
            Ok(at)
        });
        match found {
            Ok(at) => self.continue_cut_off(at, reply),
            Err(error) => reply.err(error),
        }
    }

    fn retry_job(&mut self, cmd: Cmd) {
        let Cmd { args, reply, .. } = cmd;
        let found = self.ctx.acting().and_then(|()| {
            let id = commands::job_id(&args)?;
            let at = self
                .jobs
                .iter()
                .position(|job| job.id == id)
                .ok_or_else(|| CmdError::not_found(format!("no job {id}")))?;
            retryable(&self.jobs[at]).map(|()| at)
        });
        match found {
            Ok(at) if self.jobs[at].undoing.is_some() => {
                self.undo_again(at);
                reply.ok(json!({}));
            }
            Ok(at) => self.continue_cut_off(at, reply),
            Err(error) => reply.err(error),
        }
    }

    fn undo_again(&mut self, at: usize) {
        let id = self.jobs[at].id;
        self.withdraw_end_note(id);
        let window = self.jobs[at].request.window.clone();
        let undoable = self.taken_undo(id, window.as_deref());
        let job = &mut self.jobs[at];
        job.undoable = undoable;
        job.problems.clear();
        job.left_in_both.clear();
        job.request.retrying = true;
        job.request.on_clash = Some(ClashAnswer::Skip);
        job.phase = Phase::Queued;
        job.scanned = false;
        job.rate = None;
        job.ended = None;
        job.ended_at = None;
    }

    fn continue_cut_off(&mut self, at: usize, reply: Reply) {
        let job = &self.jobs[at];
        if !self.readmitting.insert(job.id) {
            return reply.err(being_readmitted(job.id));
        }
        let request = job.rerun();
        self.check(request, reply, Some(job.id));
    }

    fn taken_undo(&mut self, id: JobId, window: Option<&str>) -> Vec<Undoable> {
        let now = Instant::now();
        let tokens: Vec<String> = [
            self.undo.token_of(id, now),
            self.undo.forever_of(id, now).map(|(token, _)| token),
        ]
        .into_iter()
        .flatten()
        .map(str::to_owned)
        .collect();
        tokens
            .iter()
            .filter_map(|token| self.undo.take(token, window, now))
            .flat_map(|plan| plan.items.clone())
            .collect()
    }

    fn answer_password(&mut self, cmd: Cmd) {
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
            if let Some((asked, _)) = job.password_prompt.take() {
                prompter.done(&asked);
            }
        } else {
            prompter.checking(prompt);
        }
        reply.ok(json!({}));
    }

    fn steer(&mut self, verb: &str, args: &Value) -> Result<Value, CmdError> {
        let id = match verb {
            "fileops.pause" | "fileops.resume" | "fileops.cancel" | "fileops.start_now"
            | "fileops.dismiss" | "fileops.answer" | "fileops.discard" => commands::job_id(args)?,
            verb => return Err(CmdError::unknown(format!("no command {verb}"))),
        };
        if verb == "fileops.answer" {
            self.ctx.acting()?;
        }
        let at = self
            .jobs
            .iter()
            .position(|job| job.id == id)
            .ok_or_else(|| CmdError::not_found(format!("no job {id}")))?;
        let job = &mut self.jobs[at];
        match verb {
            "fileops.pause" => pause(job),
            "fileops.resume" => resume(job),
            "fileops.cancel" => cancel(job),
            "fileops.start_now" => job.forced = true,
            "fileops.answer" => {
                answer_clashes(job, args)?;
                self.publish_clashes(id);
            }
            _ => {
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
            }
        }
        Ok(json!({}))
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
                cancel(job);
            }
        }
        Ok(json!({}))
    }

    fn note(&mut self, id: JobId, note: Note) -> bool {
        let Some(job) = self.jobs.iter_mut().find(|job| job.id == id) else {
            return true;
        };
        if job.asks == Asks::Nobody && matches!(note, Note::Asking { .. } | Note::Password { .. }) {
            cancel(job);
            return false;
        }
        let shown_on_the_tick = matches!(
            note,
            Note::Problem(_) | Note::LeftInBoth(_) | Note::Undoable(_)
        );
        let lists_change = matches!(note, Note::Asking { .. } | Note::Ended(_));
        match note {
            Note::Entered(phase) => {
                job.scanned |= matches!(phase, Phase::Running | Phase::Flushing);
                job.phase = phase;
                job.refresh(Instant::now().into_std());
            }
            Note::Asking { clashes, msg, rows } => {
                job.scanned = true;
                job.clashes = clashes;
                job.clash_msg = msg;
                job.clash_rows = rows;
                job.phase = Phase::Asking;
                job.refresh(Instant::now().into_std());
            }
            Note::Problem(problem) => job.problems.push(problem),
            Note::LeftInBoth(path) => job.left_in_both.push(path),
            Note::Undoable(item) => job.undoable.push(item),
            Note::Settled(settled) => {
                job.settled.insert(settled.source.clone(), settled);
            }
            Note::Password { archive } => {
                let (open, failed) = match job.password_prompt.take() {
                    Some((prompt, failed)) => (Some(prompt), failed + 1),
                    None => (None, 0),
                };
                let asked = Asked {
                    archive: &archive,
                    window: job.request.window.as_deref(),
                };
                let prompt = prompter(&self.ctx).ask(&asked, open.as_deref(), failed);
                job.password_prompt = Some((prompt, failed));
            }
            Note::PasswordTaken => {
                if let Some((prompt, _)) = job.password_prompt.take() {
                    prompter(&self.ctx).done(&prompt);
                }
            }
            Note::Ended(end) => self.job_ended(id, end),
        }
        if lists_change {
            self.publish_clashes(id);
        }
        shown_on_the_tick
    }

    fn job_ended(&mut self, id: JobId, end: End) {
        let Some(job) = self.jobs.iter_mut().find(|job| job.id == id) else {
            return;
        };
        if let Some((prompt, _)) = job.password_prompt.take() {
            prompter(&self.ctx).done(&prompt);
        }
        if job.request.kind.reaches_into_trashes() {
            self.trash_news.touched();
        }
        ended(job, end);
        let note = end_note::note_of(job);
        self.post_end_note(note);
    }

    fn follow_clashes(&mut self, verb: &str, args: &Value) {
        let topic = args["topic"].as_str().unwrap_or_default();
        let Some(id) = topic.strip_prefix(TOPIC_FAMILY) else {
            return;
        };
        if verb == "topic.close" {
            self.clash_lists.remove(topic);
            return;
        }
        self.clash_lists.insert(topic.to_string());
        match id.parse() {
            Ok(id) => self.publish_clashes(id),
            Err(_) => self.ctx.list(topic, Vec::new()),
        }
    }

    fn publish_clashes(&self, id: JobId) {
        let topic = format!("{TOPIC_FAMILY}{id}");
        if !self.clash_lists.contains(&topic) {
            return;
        }
        let rows = self
            .jobs
            .iter()
            .find(|job| job.id == id && job.phase == Phase::Asking)
            .map(|job| job.clash_rows.clone())
            .unwrap_or_default();
        self.ctx.list(&topic, rows);
    }

    fn tick(&mut self) {
        let now = Instant::now().into_std();
        for job in self.jobs.iter_mut().filter(|job| job.control.is_some()) {
            job.refresh(now);
        }
    }

    fn settle_tick(&mut self) {
        let ticking = self
            .jobs
            .iter()
            .any(|job| job.control.is_some() && !job.paused && job.phase != Phase::Asking);
        self.tick_at = match (ticking, self.tick_at) {
            (false, _) => None,
            (true, Some(at)) if at > Instant::now() => Some(at),
            (true, _) => Some(Instant::now() + TICK),
        };
    }

    fn forget_at(&self) -> Option<Instant> {
        let rows = self
            .jobs
            .iter()
            .filter(|job| !job.kept_until_dismissed())
            .filter_map(|job| job.ended_at)
            .min()
            .map(|ended| Instant::from_std(ended) + FORGET_AFTER);
        rows.into_iter().chain(self.undo.next_expiry()).min()
    }

    fn forget(&mut self) {
        self.undo.forget_expired(Instant::now());
        let now = Instant::now().into_std();
        self.jobs.retain(|job| {
            job.kept_until_dismissed()
                || job.sweeping()
                || job.ended_at.is_none_or(|ended| now < ended + FORGET_AFTER)
        });
    }

    fn start_ready(&mut self) {
        let waiting: Vec<Waiting> = self
            .jobs
            .iter()
            .map(|job| Waiting {
                id: job.id,
                lane: job.lane,
                phase: job.phase,
                forced: job.forced,
            })
            .collect();
        let decision = lane::decide(&waiting);
        for (id, holder) in decision.waits {
            if let Some(job) = self.jobs.iter_mut().find(|job| job.id == id) {
                job.waits_for = Some(holder);
            }
        }
        let mut ended_at_start = Vec::new();
        for id in decision.start {
            if let Some(job) = self.jobs.iter_mut().find(|job| job.id == id) {
                start(job, &self.notes, &self.journal_folder, &self.unlocked);
                ended_at_start.push(end_note::note_of(job));
            }
        }
        for note in ended_at_start {
            self.post_end_note(note);
        }
    }

    fn post_end_note(&self, note: Option<Value>) {
        if let Some(note) = note {
            self.ctx.hub.tell("notify", "notify.post", note);
        }
    }

    fn withdraw_end_note(&self, id: JobId) {
        let key = end_note::key_of(id);
        self.ctx
            .hub
            .tell("notify", "notify.withdraw", json!({ "key": key }));
    }

    fn end_note_answered(&self, args: &Value) {
        if end_note::asks_to_show(args) {
            self.ctx
                .event("ui", "ui.open", json!({ "panel": "fileops", "args": [] }));
        }
    }

    fn publish(&self) {
        let at = Instant::now();
        let now = at.into_std();
        let rows = self
            .jobs
            .iter()
            .rev()
            .map(|job| {
                let forever = self.undo.forever_of(job.id, at);
                job.row(now, self.undo.token_of(job.id, at), forever)
            })
            .collect();
        self.ctx.list(TOPIC, rows);
        let active: Vec<_> = self.jobs.iter().filter_map(|job| job.active(now)).collect();
        let troubled = self
            .jobs
            .iter()
            .filter(|job| job.waits_for_the_user())
            .count();
        self.ctx.state(SUMMARY, summary::summary(&active, troubled));
        self.arrivals
            .set(self.jobs.iter().filter_map(Job::arrival).collect());
    }
}

fn start(
    job: &mut Job,
    notes: &UnboundedSender<(JobId, Note)>,
    journal_folder: &Path,
    unlocked: &Unlocked,
) {
    let owner = StopOnDrop::default();
    let pause = PauseGate::default();
    let (answers, answered) = mpsc::channel();
    job.progress = Arc::new(Progress::default());
    job.phase = Phase::Scanning;
    job.waits_for = None;
    let mut work = Work::new(
        job.id,
        job.request.clone(),
        Arc::clone(&job.progress),
        Controls {
            stop: owner.flag(),
            pause: pause.clone(),
            answers: answered,
            notes: notes.clone(),
        },
    );
    work = work
        .for_job(
            Some((journal_folder.to_path_buf(), job.started)),
            job.undoing.clone(),
        )
        .with_runtime(tokio::runtime::Handle::current())
        .unlocking_with(unlocked.clone());
    let mut control = Control {
        owner,
        pause,
        answers: Some(answers),
        helper: None,
    };
    let spawned = if helped_job::wants_helper(&job.request, job.undoing.as_deref()) {
        let bridge = Bridge {
            id: job.id,
            progress: Arc::clone(&job.progress),
            notes: notes.clone(),
            stop: control.owner.flag(),
        };
        let journal = Some((journal_folder, job.started));
        helped_job::start(&job.request, job.undoing.as_deref(), journal, bridge)
            .map(|started| {
                control.owner.owns(started.bridge.abort_handle());
                control.helper = Some(started.helped);
            })
            .map_err(|error| error.to_string())
    } else {
        thread::Builder::new()
            .name(format!("fileops-{}", job.id))
            .spawn(move || worker::run(&work))
            .map(drop)
            .map_err(|error| error.to_string())
    };
    job.control = Some(control);
    if let Err(error) = spawned {
        job.problems.push(Problem {
            path: job.request.sources.first().cloned().unwrap_or_default(),
            code: ProblemCode::Failed,
            msg: format!("Couldn't start: {error}"),
        });
        ended(job, End::Done);
    }
}

fn prompter(ctx: &Ctx) -> Prompter {
    Prompter {
        hub: ctx.hub.clone(),
        owner: ctx.id,
    }
}

fn ended(job: &mut Job, end: End) {
    let now = Instant::now().into_std();
    job.refresh(now);
    job.phase = match end {
        End::Done => Phase::Done,
        End::Halted(Halt::Canceled) => Phase::Canceled,
        End::Halted(halt) => {
            let (code, msg) = match halt {
                Halt::NoSpace => (ProblemCode::NoSpace, "The drive is full"),
                _ => (ProblemCode::ReadOnly, "The drive became read-only"),
            };
            job.problems.push(Problem {
                path: job.request.into.clone().unwrap_or_default(),
                code,
                msg: msg.into(),
            });
            Phase::Failed
        }
    };
    job.paused = false;
    job.clash_rows = Vec::new();
    job.control = None;
    job.ended = Some(now_s());
    job.ended_at = Some(now);
}

fn pause(job: &mut Job) {
    if let Some(control) = &job.control {
        control.set_paused(true);
        job.paused = true;
    }
}

fn resume(job: &mut Job) {
    if let Some(control) = &job.control {
        control.set_paused(false);
        job.paused = false;
        job.rate = None;
    }
}

fn cancel(job: &mut Job) {
    let stalled = job.shown_phase(Instant::now().into_std()) == Phase::Stalled;
    match &mut job.control {
        Some(control) => control.cancel(stalled),
        None if job.phase == Phase::Queued => ended(job, End::Halted(Halt::Canceled)),
        None => {}
    }
}

fn still_sweeping() -> CmdError {
    CmdError::bad_request(
        "Its unfinished pieces are still being removed; try again in a moment".into(),
    )
}

fn being_readmitted(id: JobId) -> CmdError {
    CmdError::bad_request(format!("job {id} is being checked to start again"))
}

fn retryable(job: &Job) -> Result<(), CmdError> {
    if job.phase == Phase::Interrupted {
        return Err(CmdError::bad_request(format!(
            "job {} was cut off by a restart; use fileops.continue",
            job.id
        )));
    }
    if job.can_retry() {
        return Ok(());
    }
    Err(CmdError::bad_request(format!(
        "job {} has nothing to retry",
        job.id
    )))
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

fn making_folder(args: &Value) -> Making {
    match archive_edits::new_folder_request(args) {
        Some(request) => Making::Edit(request),
        None => Making::Made(commands::new_folder(args)),
    }
}

fn answer_clashes(job: &mut Job, args: &Value) -> Result<(), CmdError> {
    let answer = match args.get("each") {
        Some(each) => Answer::Each(clash_list::ticks(each, job.clashes)?),
        None => Answer::All(commands::clash_answer(
            crate::args::text(args, "all")?,
            "all",
        )?),
    };
    let control = job
        .control
        .as_ref()
        .filter(|_| job.phase == Phase::Asking)
        .ok_or_else(|| CmdError::bad_request(format!("job {} isn't asking", job.id)))?;
    if !control.answer(answer) {
        return Err(CmdError::bad_request(format!("job {} has ended", job.id)));
    }
    job.phase = Phase::Running;
    job.clash_rows = Vec::new();
    Ok(())
}

fn started(id: JobId, made: Option<&Path>) -> Value {
    match made {
        Some(path) => json!({"job": id.to_string(), "path": wire_path(path)}),
        None => json!({"job": id.to_string()}),
    }
}
