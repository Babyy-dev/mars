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
use super::super::files::places;
use super::archive_edits;
use super::clash_list::{self, TOPIC_FAMILY};
use super::clip;
use super::commands;
use super::extracting;
use super::helped::{self, Bridge};
use super::job::{Answer, ClashAnswer, Halt, JobId, JobKind, Phase, Problem, Request};
use super::job_row::{Control, Job};
use super::journal::{self, CutOff};
use super::lane::{self, Lane, Waiting};
use super::plan;
use super::progress::Progress;
use super::summary;
use super::undo::{UndoBook, UndoPlan};
use super::work::{Controls, End, Note, Work};
use super::worker;
use super::{SUMMARY, TOPIC};
use crate::mailbox::{Cmd, CmdError, Reply};
use crate::module::Ctx;
use crate::util::arrivals::ArrivalBoard;
use crate::util::jobs::{PauseGate, StopOnDrop};
use crate::util::send_if_listening;
use crate::util::{now_s, sleep_until};

const TICK: Duration = Duration::from_millis(250);
const FORGET_AFTER: Duration = Duration::from_mins(10);
const FILE_SYSTEM_LIMIT: Duration = Duration::from_secs(2);

enum Finished {
    Admitted {
        reply: Reply,
        request: Box<Request>,
        verdict: Result<Option<Lane>, CmdError>,
        place: Option<PathBuf>,
        reused: Option<JobId>,
    },
    Answered,
    Edit {
        reply: Reply,
        request: Box<Request>,
    },
    Made {
        reply: Reply,
        made: Result<commands::Made, CmdError>,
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
    unlocked: Unlocked,
    undo: UndoBook,
    journal_folder: PathBuf,
    clash_lists: HashSet<String>,
}

impl Serving {
    #[must_use]
    pub(super) fn new(ctx: Ctx, arrivals: ArrivalBoard, unlocked: Unlocked) -> Serving {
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
            undo: UndoBook::default(),
            journal_folder: journal::folder(),
            clash_lists: HashSet::new(),
        }
    }

    pub(super) async fn run(mut self) -> anyhow::Result<()> {
        let folder = self.journal_folder.clone();
        let mut cut_off =
            tokio::task::spawn_blocking(move || journal::cut_off_jobs(&folder)).await?;
        for cut in &mut cut_off {
            let folders = std::mem::take(&mut cut.parts_on_mounts);
            if !folders.is_empty() {
                let (id, notes) = (cut.id, self.notes.clone());
                tokio::spawn(async move {
                    for problem in helped::remove_parts(id, folders).await {
                        send_if_listening(&notes, (id, Note::Problem(problem)));
                    }
                });
            }
        }
        self.interrupted(cut_off);
        self.publish();
        loop {
            let forget_at = self.forget_at();
            tokio::select! {
                cmd = self.ctx.cmd() => self.answer(cmd),
                Some((job, note)) = self.noted.recv() => self.note(job, note),
                Some(done) = self.pending.join_next(), if !self.pending.is_empty() => {
                    if let Ok(finished) = done {
                        self.finished(finished);
                    }
                }
                () = sleep_until(self.tick_at) => self.tick(),
                () = sleep_until(forget_at) => self.forget(),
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
            "fileops.new_folder" => return self.answer_new_folder(cmd),
            "fileops.new_file" => return self.answer_making(cmd, commands::new_file),
            "fileops.undo" => return self.start_undo(cmd),
            "fileops.continue" => return self.continue_job(cmd),
            "fileops.clip" => return self.answer_clip(cmd),
            "fileops.clipped" => return self.answer_pasted(cmd),
            "prompt.answer" | "prompt.cancel" => return self.answer_password(cmd),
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

    fn answer_making(&mut self, cmd: Cmd, make: fn(&Value) -> Result<commands::Made, CmdError>) {
        if let Err(error) = self.ctx.acting() {
            return cmd.reply.err(error);
        }
        let Cmd { args, reply, .. } = cmd;
        self.pending.spawn_blocking(move || Finished::Made {
            reply,
            made: make(&args),
        });
    }

    fn answer_new_folder(&mut self, cmd: Cmd) {
        if let Err(error) = self.ctx.acting() {
            return cmd.reply.err(error);
        }
        let Cmd { args, reply, .. } = cmd;
        self.pending
            .spawn_blocking(move || match archive_edits::new_folder_request(&args) {
                Some(request) => Finished::Edit {
                    reply,
                    request: Box::new(request),
                },
                None => Finished::Made {
                    reply,
                    made: commands::new_folder(&args),
                },
            });
    }

    fn answer_clip(&mut self, cmd: Cmd) {
        let Cmd { args, reply, .. } = cmd;
        self.pending.spawn(async move {
            reply.send(clip::offer(args).await);
            Finished::Answered
        });
    }

    fn answer_pasted(&mut self, cmd: Cmd) {
        let Cmd { args, reply, .. } = cmd;
        self.pending.spawn(async move {
            reply.send(clip::pasted(args).await);
            Finished::Answered
        });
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
        self.pending.spawn(async move {
            let checking = request.clone();
            let checked = tokio::task::spawn_blocking(move || {
                let mut checking = checking;
                if let Err(error) = archive_edits::routed(&mut checking) {
                    return (Err(error), None, checking);
                }
                if checking.kind == JobKind::Copy
                    && checking
                        .sources
                        .iter()
                        .any(|source| extracting::is_inside_an_archive(source))
                {
                    checking.kind = JobKind::Extract;
                }
                if checking.retrying {
                    checking
                        .sources
                        .retain(|source| source.symlink_metadata().is_ok());
                }
                let place = checking.into.as_deref().and_then(places::place_holding);
                (plan::admitted(&checking), place, checking)
            });
            let (verdict, place, request) =
                match tokio::time::timeout(FILE_SYSTEM_LIMIT, checked).await {
                    Ok(Ok((verdict, place, checked))) => (verdict, place, checked),
                    Ok(Err(_)) | Err(_) => (
                        Err(CmdError::unavailable(
                            "That place didn't answer in time".into(),
                        )),
                        None,
                        request,
                    ),
                };
            Finished::Admitted {
                reply,
                request: Box::new(request),
                verdict,
                place,
                reused,
            }
        });
    }

    fn finished(&mut self, finished: Finished) {
        if let Finished::Edit { reply, request } = finished {
            return self.check(*request, reply, None);
        }
        if let Finished::Made { reply, made } = finished {
            return match made {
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
            };
        }
        let Finished::Admitted {
            reply,
            request,
            verdict,
            place,
            reused,
        } = finished
        else {
            return;
        };
        match verdict {
            Ok(lane) => {
                let Some(reply) = self.coalesced(&request, reply) else {
                    return;
                };
                let id = reused.unwrap_or_else(|| self.next_id());
                let mut job = Job::new(id, *request, lane, now_s());
                job.place = place;
                let made = archive_edits::new_folder_path(&job.request);
                self.jobs.push(job);
                reply.ok(started(id, made.as_deref()));
            }
            Err(error) => reply.err(error),
        }
    }

    fn coalesced(&mut self, request: &Request, reply: Reply) -> Option<Reply> {
        if request.kind != JobKind::ArchiveEdit {
            return Some(reply);
        }
        let Some(queued) = self.jobs.iter_mut().find(|job| {
            job.request.kind == JobKind::ArchiveEdit
                && job.phase == Phase::Queued
                && job.request.into == request.into
                && !archive_edits::conflict(&job.request.edits, &request.edits)
        }) else {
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
            let Some(kind) = JobKind::named(&cut.kind) else {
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
            };
            let mut job = Job::new(cut.id, request, None, cut.started);
            job.phase = Phase::Interrupted;
            job.problems = cut.problems;
            job.ended = Some(now_s());
            job.ended_at = Some(now);
            self.jobs.push(job);
        }
    }

    fn start_undo(&mut self, cmd: Cmd) {
        let Cmd { args, reply, .. } = cmd;
        let plan = self.ctx.acting().and_then(|()| {
            let now = Instant::now();
            let token = match crate::args::optional_text(&args, "undo")? {
                Some(token) => Some(token),
                None => crate::args::optional_text(&args, "window")?
                    .and_then(|window| self.undo.latest_of(window, now)),
            };
            let token = token.map(str::to_string);
            token
                .and_then(|token| self.undo.take(&token, now))
                .ok_or_else(|| CmdError::not_found("There is nothing to undo".into()))
        });
        let window = crate::args::optional_text(&args, "window").ok().flatten();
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
            let plan = UndoPlan {
                undoes: Some(job.request.kind),
                items: std::mem::take(&mut job.undoable),
            };
            let window = job
                .request
                .window
                .clone()
                .filter(|_| job.request.kind != JobKind::Undo);
            self.undo.keep(job.id, window, plan, now);
        }
    }

    fn continue_job(&mut self, cmd: Cmd) {
        let Cmd { args, reply, .. } = cmd;
        let found = self.ctx.acting().and_then(|()| {
            let id = commands::job_id(&args)?;
            self.jobs
                .iter()
                .position(|job| job.id == id && job.phase == Phase::Interrupted)
                .ok_or_else(|| CmdError::not_found(format!("no interrupted job {id}")))
        });
        match found {
            Ok(at) => self.continue_cut_off(at, reply),
            Err(error) => reply.err(error),
        }
    }

    fn continue_cut_off(&mut self, at: usize, reply: Reply) {
        let job = self.jobs.remove(at);
        let mut request = job.request;
        request.retrying = true;
        request.on_clash = Some(ClashAnswer::Skip);
        self.check(request, reply, Some(job.id));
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
            | "fileops.dismiss" | "fileops.retry" | "fileops.answer" | "fileops.discard" => {
                commands::job_id(args)?
            }
            verb => return Err(CmdError::unknown(format!("no command {verb}"))),
        };
        if matches!(verb, "fileops.retry" | "fileops.answer") {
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
            "fileops.retry" => retry(job)?,
            "fileops.answer" => {
                answer_clashes(job, args)?;
                self.publish_clashes(id);
            }
            _ => {
                if !job.phase.is_over() {
                    return Err(CmdError::bad_request(format!("job {id} hasn't ended")));
                }
                self.jobs.remove(at);
            }
        }
        Ok(json!({}))
    }

    fn note(&mut self, id: JobId, note: Note) {
        let Some(job) = self.jobs.iter_mut().find(|job| job.id == id) else {
            return;
        };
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
            Note::Ended(end) => {
                if let Some((prompt, _)) = job.password_prompt.take() {
                    prompter(&self.ctx).done(&prompt);
                }
                ended(job, end);
            }
        }
        if lists_change {
            self.publish_clashes(id);
        }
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
            .filter(|job| job.problems.is_empty() && job.left_in_both.is_empty())
            .filter_map(|job| job.ended_at)
            .min()
            .map(|ended| Instant::from_std(ended) + FORGET_AFTER);
        rows.into_iter().chain(self.undo.next_expiry()).min()
    }

    fn forget(&mut self) {
        self.undo.forget_expired(Instant::now());
        let now = Instant::now().into_std();
        self.jobs.retain(|job| {
            let kept = !job.problems.is_empty() || !job.left_in_both.is_empty();
            kept || job.ended_at.is_none_or(|ended| now < ended + FORGET_AFTER)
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
        for id in decision.start {
            if let Some(job) = self.jobs.iter_mut().find(|job| job.id == id) {
                start(job, &self.notes, &self.journal_folder, &self.unlocked);
            }
        }
    }

    fn publish(&self) {
        let at = Instant::now();
        let now = at.into_std();
        let rows = self
            .jobs
            .iter()
            .rev()
            .map(|job| job.row(now, self.undo.token_of(job.id, at)))
            .collect();
        self.ctx.list(TOPIC, rows);
        let active: Vec<_> = self.jobs.iter().filter_map(|job| job.active(now)).collect();
        self.ctx.state(SUMMARY, summary::summary(&active));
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
    work = match &job.undoing {
        Some(plan) => work.undoing(Arc::clone(plan)),
        None => work.journaled(journal_folder.to_path_buf(), job.started),
    }
    .with_runtime(tokio::runtime::Handle::current())
    .unlocking_with(unlocked.clone());
    let mut control = Control {
        owner,
        pause,
        answers: Some(answers),
        helper: None,
    };
    let spawned = if helped::wants_helper(&job.request, job.undoing.as_deref()) {
        let bridge = Bridge {
            id: job.id,
            progress: Arc::clone(&job.progress),
            notes: notes.clone(),
            stop: control.owner.flag(),
        };
        let journal = Some((journal_folder, job.started));
        helped::start(&job.request, job.undoing.as_deref(), journal, bridge)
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
            code: "failed",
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
                Halt::NoSpace => ("no_space", "The drive is full"),
                _ => ("read_only", "The drive became read-only"),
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

fn retry(job: &mut Job) -> Result<(), CmdError> {
    let has_failures = job.phase == Phase::Failed || !job.problems.is_empty();
    if !job.phase.is_over() || !has_failures {
        return Err(CmdError::bad_request(format!(
            "job {} has nothing to retry",
            job.id
        )));
    }
    job.problems.clear();
    job.left_in_both.clear();
    job.request.retrying = true;
    job.request.on_clash = Some(ClashAnswer::Skip);
    job.phase = Phase::Queued;
    job.scanned = false;
    job.rate = None;
    job.ended = None;
    job.ended_at = None;
    Ok(())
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
        Some(path) => json!({"job": id.to_string(), "path": path.to_string_lossy()}),
        None => json!({"job": id.to_string()}),
    }
}
