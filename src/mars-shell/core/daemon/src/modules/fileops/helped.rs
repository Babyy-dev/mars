use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Notify;
use tokio::sync::mpsc::UnboundedSender;
use tokio::task::JoinHandle;

use super::super::files::trash::MountTable;
use super::super::props::request::{Change, Recursive, Request as PermissionsRequest};
use super::super::trash::lookup;
use super::job::{Answer, ClashAnswer, Halt, JobId, JobKind, Phase, Problem, Request, Settled};
use super::journal;
use super::mounts;
use super::progress::{Mirror, Progress};
use super::trashed::TrashedItem;
use super::undo::{UndoPlan, Undoable};
use super::work::{Controls, End, Note, Work};
use super::worker;
use crate::util::fingerprint::ItemId;
use crate::util::helper::{Call, Helper, HelperError, Reply, Teller};
use crate::util::helper_child;
use crate::util::jobs::{PauseGate, StopFlag};
use crate::util::send_if_listening;
use crate::util::wire_path::{StoredPath, path_from_wire};

const PROGRESS_EVERY: Duration = Duration::from_millis(250);
const SILENT_AFTER_CANCEL: Duration = Duration::from_secs(3);
const PARTS_QUIET_LIMIT: Duration = Duration::from_secs(10);
const KNOWN_CODES: &[&str] = &[
    "bad_name",
    "changed",
    "cut_off",
    "denied",
    "exists",
    "failed",
    "gone",
    "kept_both",
    "no_original",
    "no_space",
    "no_trash",
    "no_trash_here",
    "not_a_file",
    "not_mounted",
    "not_replaced",
    "read_only",
    "replaced_for_good",
    "special",
    "too_big",
    "unavailable",
    "unlisted",
];
const EVERY_KIND: [JobKind; 11] = [
    JobKind::Copy,
    JobKind::Move,
    JobKind::Duplicate,
    JobKind::Link,
    JobKind::Trash,
    JobKind::Delete,
    JobKind::Undo,
    JobKind::Restore,
    JobKind::Purge,
    JobKind::Empty,
    JobKind::Permissions,
];

type Journaled = Option<(PathBuf, f64)>;

#[derive(Serialize, Deserialize)]
struct JobWire {
    id: u64,
    kind: String,
    sources: Vec<StoredPath>,
    into: Option<StoredPath>,
    window: Option<String>,
    on_clash: Option<String>,
    retrying: bool,
    journal: Option<StoredPath>,
    started: f64,
    trashed: Vec<TrashedWire>,
    permissions: Option<PermissionsWire>,
    undoing: Option<UndoWire>,
    #[serde(default)]
    partly_landed: Vec<Settled>,
}

#[derive(Serialize, Deserialize)]
struct TrashedWire {
    trash: StoredPath,
    name: StoredPath,
    identity: ItemId,
}

#[derive(Serialize, Deserialize)]
struct PermissionsWire {
    paths: Vec<StoredPath>,
    change: Option<Change>,
    group: Option<u32>,
    recursive: Option<Recursive>,
}

#[derive(Serialize, Deserialize)]
struct UndoWire {
    undoes: Option<String>,
    items: Vec<Undoable>,
}

pub(super) struct Started {
    pub helped: Helped,
    pub bridge: JoinHandle<()>,
}

pub(super) struct Helped {
    teller: Teller,
    canceled: Arc<Notify>,
}

impl Helped {
    pub(super) fn tell(&self, body: Value) {
        self.teller.tell(body);
    }

    #[cfg(test)]
    pub(super) fn pid(&self) -> u32 {
        self.teller.helper().pid()
    }

    pub(super) fn cancel(&self, stalled: bool) {
        self.teller.tell(json!({"cancel": true}));
        if stalled {
            self.teller.helper().kill();
        } else {
            self.canceled.notify_one();
        }
    }
}

#[must_use]
pub(super) fn wants_helper(request: &Request, undoing: Option<&UndoPlan>) -> bool {
    if request.kind == JobKind::Extract {
        return false;
    }
    let table = MountTable::read();
    let mut asked = HashSet::new();
    let every_trash = if request.kind == JobKind::Empty && request.sources.is_empty() {
        lookup::drive_tops(&table)
    } else {
        Vec::new()
    };
    let planned = undoing
        .into_iter()
        .flat_map(|plan| &plan.items)
        .flat_map(|item| {
            let trash = match item {
                Undoable::Trashed(trashed) => Some(trashed.trash.as_path()),
                _ => None,
            };
            [Some(item.shown_path()), Some(item.returns_to()), trash]
                .into_iter()
                .flatten()
        });
    request
        .sources
        .iter()
        .chain(&request.into)
        .chain(&every_trash)
        .map(PathBuf::as_path)
        .chain(planned)
        .filter(|path| asked.insert(*path))
        .any(|path| mounts::stallable_top_in(&table, path).is_some())
}

pub(super) struct Bridge {
    pub id: JobId,
    pub progress: Arc<Progress>,
    pub notes: UnboundedSender<(JobId, Note)>,
    pub stop: StopFlag,
}

pub(super) fn start(
    request: &Request,
    undoing: Option<&UndoPlan>,
    journal: Option<(&Path, f64)>,
    bridge: Bridge,
) -> Result<Started, HelperError> {
    let wire = JobWire {
        id: bridge.id.0,
        kind: request.kind.as_str().to_string(),
        sources: request
            .sources
            .iter()
            .map(|path| StoredPath::from(path.as_path()))
            .collect(),
        into: request.into.as_deref().map(StoredPath::from),
        window: request.window.clone(),
        on_clash: request
            .on_clash
            .map(|answer| clash_text(answer).to_string()),
        retrying: request.retrying,
        journal: journal.map(|(folder, _)| StoredPath::from(folder)),
        started: journal.map_or(0.0, |(_, started)| started),
        trashed: request.trashed.iter().map(trashed_to_wire).collect(),
        permissions: request.permissions.as_ref().map(permissions_to_wire),
        undoing: undoing.map(|plan| UndoWire {
            undoes: plan.undoes.map(|kind| kind.as_str().to_string()),
            items: plan.items.clone(),
        }),
        partly_landed: request.partly_landed.clone(),
    };
    let args = serde_json::to_value(wire).map_err(|error| HelperError::Spawn(error.into()))?;
    let call = Helper::spawn(Duration::ZERO)?.call("fileops.job", args)?;
    let canceled = Arc::new(Notify::new());
    let helped = Helped {
        teller: call.teller(),
        canceled: Arc::clone(&canceled),
    };
    Ok(Started {
        helped,
        bridge: tokio::spawn(bridged(call, bridge, canceled)),
    })
}

async fn bridged(mut call: Call, bridge: Bridge, canceled: Arc<Notify>) {
    let mut ended = false;
    let mut canceling = false;
    let gone = loop {
        let silent_after_cancel = async {
            if canceling {
                tokio::time::sleep(SILENT_AFTER_CANCEL).await;
            } else {
                std::future::pending::<()>().await;
            }
        };
        let reply = tokio::select! {
            reply = call.next() => reply,
            () = canceled.notified(), if !canceling => {
                canceling = true;
                continue;
            }
            () = silent_after_cancel => {
                call.helper().kill();
                continue;
            }
        };
        match reply {
            Reply::Note(body) => {
                if let Some(mirror) = body.get("progress") {
                    if let Ok(mirror) = serde_json::from_value::<Mirror>(mirror.clone()) {
                        bridge.progress.copy_from(mirror);
                    }
                } else if let Some(note) = note_from_wire(&body) {
                    ended |= matches!(note, Note::Ended(_));
                    send_if_listening(&bridge.notes, (bridge.id, note));
                }
            }
            Reply::Done(_) => return,
            Reply::Failed(failure) => break failure.msg,
            Reply::Gone => break "The helper doing it stopped".to_string(),
        }
    };
    if !ended {
        ended_without_answer(&bridge, gone);
    }
}

fn ended_without_answer(bridge: &Bridge, gone: String) {
    let canceled = bridge.stop.is_set();
    let msg = if canceled {
        "Stopped while the place wasn't answering; unfinished pieces stay until it answers again"
            .to_string()
    } else {
        gone
    };
    let problem = Problem {
        path: PathBuf::new(),
        code: "failed",
        msg,
    };
    send_if_listening(&bridge.notes, (bridge.id, Note::Problem(problem)));
    let end = if canceled {
        End::Halted(Halt::Canceled)
    } else {
        End::Done
    };
    send_if_listening(&bridge.notes, (bridge.id, Note::Ended(end)));
}

pub(super) struct PartsSwept {
    pub problems: Vec<Problem>,
    pub answered: bool,
}

pub(super) async fn remove_parts(job: JobId, folders: Vec<PathBuf>) -> PartsSwept {
    let args = json!({
        "job": job.0,
        "folders": folders.iter().map(|folder| StoredPath::from(folder.as_path())).collect::<Vec<_>>(),
    });
    let answered = match Helper::spawn(Duration::ZERO)
        .and_then(|helper| helper.call("fileops.remove_parts", args))
    {
        Ok(call) => call.answer_within(PARTS_QUIET_LIMIT).await,
        Err(error) => Err(error),
    };
    match answered {
        Ok(answer) => PartsSwept {
            problems: answer["problems"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|wire| match note_from_wire(wire) {
                    Some(Note::Problem(problem)) => Some(problem),
                    _ => None,
                })
                .collect(),
            answered: true,
        },
        Err(error) => parts_left(folders, &error),
    }
}

pub(super) async fn swept_safely(
    folders: Vec<PathBuf>,
    sweep: impl Future<Output = PartsSwept> + Send + 'static,
) -> PartsSwept {
    match tokio::spawn(sweep).await {
        Ok(swept) => swept,
        Err(broke) => parts_left(folders, &broke),
    }
}

fn parts_left(folders: Vec<PathBuf>, error: &dyn std::fmt::Display) -> PartsSwept {
    PartsSwept {
        problems: folders
            .into_iter()
            .map(|path| Problem {
                path,
                code: "failed",
                msg: format!("Unfinished pieces here couldn't be removed: {error}"),
            })
            .collect(),
        answered: false,
    }
}

pub(crate) fn run_remove_parts(request: helper_child::Request) {
    let job = request.args["job"].as_u64();
    let folders: Option<Vec<StoredPath>> =
        serde_json::from_value(request.args["folders"].clone()).ok();
    let (Some(job), Some(folders)) = (job, folders) else {
        return request.fail("bad_request", "no job or folders");
    };
    let folders: Vec<PathBuf> = folders.into_iter().map(PathBuf::from).collect();
    let problems: Vec<Value> = journal::parts_removed(&folders, job)
        .into_iter()
        .filter_map(|problem| note_to_wire(&Note::Problem(problem)))
        .collect();
    request.done(json!({ "problems": problems }));
}

#[must_use]
pub(super) fn answer_wire(answer: &Answer) -> Value {
    match answer {
        Answer::All(answer) => json!({"all": clash_text(*answer)}),
        Answer::Each(answers) => {
            let each: Vec<&str> = answers.iter().map(|answer| clash_text(*answer)).collect();
            json!({ "each": each })
        }
        Answer::Password(_) => Value::Null,
    }
}

fn answer_from_wire(wire: &Value) -> Option<Answer> {
    if let Some(all) = wire["all"].as_str() {
        return all.parse().ok().map(Answer::All);
    }
    let each = wire["each"].as_array()?;
    let answers: Option<Vec<ClashAnswer>> = each
        .iter()
        .map(|answer| answer.as_str()?.parse().ok())
        .collect();
    answers.map(Answer::Each)
}

fn clash_text(answer: ClashAnswer) -> &'static str {
    match answer {
        ClashAnswer::Replace => "replace",
        ClashAnswer::KeepBoth => "keep_both",
        ClashAnswer::Skip => "skip",
    }
}

fn note_to_wire(note: &Note) -> Option<Value> {
    Some(match note {
        Note::Entered(phase) => json!({"phase": phase.as_str()}),
        Note::Asking { clashes, msg, rows } => {
            json!({"asking": {"clashes": clashes, "msg": msg, "rows": rows}})
        }
        Note::Problem(problem) => json!({"problem": {
            "path": StoredPath::from(problem.path.as_path()),
            "code": problem.code,
            "msg": problem.msg,
        }}),
        Note::LeftInBoth(path) => json!({"left_in_both": StoredPath::from(path.as_path())}),
        Note::Undoable(item) => json!({"undoable": serde_json::to_value(item).ok()?}),
        Note::Settled(settled) => json!({"settled": serde_json::to_value(settled).ok()?}),
        Note::Ended(end) => json!({"ended": end_text(*end)}),
        Note::Password { .. } | Note::PasswordTaken => return None,
    })
}

fn note_from_wire(wire: &Value) -> Option<Note> {
    if let Some(phase) = wire.get("phase") {
        return phase_named(phase.as_str()?).map(Note::Entered);
    }
    if let Some(asking) = wire.get("asking") {
        return Some(Note::Asking {
            clashes: usize::try_from(asking["clashes"].as_u64()?).ok()?,
            msg: asking["msg"].as_str()?.to_string(),
            rows: asking["rows"].as_array()?.clone(),
        });
    }
    if let Some(problem) = wire.get("problem") {
        let code = problem["code"].as_str()?;
        return Some(Note::Problem(Problem {
            path: path_from_wire(&problem["path"])?,
            code: KNOWN_CODES
                .iter()
                .find(|known| **known == code)
                .copied()
                .unwrap_or("failed"),
            msg: problem["msg"].as_str()?.to_string(),
        }));
    }
    if let Some(path) = wire.get("left_in_both") {
        return Some(Note::LeftInBoth(path_from_wire(path)?));
    }
    if let Some(settled) = wire.get("settled") {
        return serde_json::from_value(settled.clone())
            .ok()
            .map(Note::Settled);
    }
    if let Some(item) = wire.get("undoable") {
        return serde_json::from_value(item.clone())
            .ok()
            .map(Note::Undoable);
    }
    let end = match wire.get("ended")?.as_str()? {
        "done" => End::Done,
        "canceled" => End::Halted(Halt::Canceled),
        "no_space" => End::Halted(Halt::NoSpace),
        _ => End::Halted(Halt::ReadOnly),
    };
    Some(Note::Ended(end))
}

fn end_text(end: End) -> &'static str {
    match end {
        End::Done => "done",
        End::Halted(Halt::Canceled) => "canceled",
        End::Halted(Halt::NoSpace) => "no_space",
        End::Halted(Halt::ReadOnly) => "read_only",
    }
}

fn phase_named(name: &str) -> Option<Phase> {
    [
        Phase::Scanning,
        Phase::Running,
        Phase::Asking,
        Phase::Flushing,
    ]
    .into_iter()
    .find(|phase| phase.as_str() == name)
}

fn kind_named(name: &str) -> Option<JobKind> {
    EVERY_KIND.into_iter().find(|kind| kind.as_str() == name)
}

fn trashed_to_wire(item: &TrashedItem) -> TrashedWire {
    TrashedWire {
        trash: StoredPath::from(item.trash.as_path()),
        name: StoredPath::from(Path::new(&item.name)),
        identity: item.item,
    }
}

fn permissions_to_wire(request: &PermissionsRequest) -> PermissionsWire {
    PermissionsWire {
        paths: request
            .paths
            .iter()
            .map(|path| StoredPath::from(path.as_path()))
            .collect(),
        change: request.change,
        group: request.group,
        recursive: request.recursive,
    }
}

struct Wired {
    id: JobId,
    request: Request,
    journal: Journaled,
    undoing: Option<UndoPlan>,
}

fn request_from_wire(wire: JobWire) -> Option<Wired> {
    let request = Request {
        kind: kind_named(&wire.kind)?,
        sources: wire.sources.into_iter().map(PathBuf::from).collect(),
        into: wire.into.map(PathBuf::from),
        window: wire.window,
        on_clash: match wire.on_clash {
            Some(answer) => Some(answer.parse().ok()?),
            None => None,
        },
        retrying: wire.retrying,
        trashed: wire
            .trashed
            .into_iter()
            .map(|item| TrashedItem {
                trash: PathBuf::from(item.trash),
                name: PathBuf::from(item.name).into_os_string(),
                item: item.identity,
            })
            .collect(),
        permissions: wire.permissions.map(|asked| PermissionsRequest {
            paths: asked.paths.into_iter().map(PathBuf::from).collect(),
            change: asked.change,
            group: asked.group,
            recursive: asked.recursive,
        }),
        edits: Vec::new(),
        partly_landed: wire.partly_landed,
    };
    let journal = wire
        .journal
        .map(|folder| (PathBuf::from(folder), wire.started));
    let undoing = match wire.undoing {
        Some(plan) => Some(UndoPlan {
            undoes: match plan.undoes {
                Some(name) => Some(kind_named(&name)?),
                None => None,
            },
            items: plan.items,
        }),
        None => None,
    };
    Some(Wired {
        id: JobId(wire.id),
        request,
        journal,
        undoing,
    })
}

pub(crate) fn run_job(mut request: helper_child::Request) {
    let parsed = serde_json::from_value::<JobWire>(request.args.clone())
        .ok()
        .and_then(request_from_wire);
    let Some(Wired {
        id,
        request: job_request,
        journal,
        undoing,
    }) = parsed
    else {
        return request.fail("bad_request", "not a job this helper runs");
    };
    let stop = crate::util::jobs::StopOnDrop::default();
    let pause = PauseGate::default();
    let (answers, answered) = mpsc::channel();
    let (notes, mut noted) = tokio::sync::mpsc::unbounded_channel();
    let progress = Arc::new(Progress::default());
    let work = Work::new(
        id,
        job_request,
        Arc::clone(&progress),
        Controls {
            stop: stop.flag(),
            pause: pause.clone(),
            answers: answered,
            notes,
        },
    );
    let work = work.for_job(journal, undoing.map(Arc::new));
    if let Some(told) = request.take_told() {
        let steering = Steering {
            stop: stop.flag(),
            pause,
            answers,
        };
        let _steering_ends_with_the_request = thread::Builder::new()
            .name("helper-steer".into())
            .spawn(move || steering.follow(&told));
    }
    let writer = request.writer();
    let (finished, finishing) = mpsc::channel::<()>();
    thread::scope(|scope| {
        scope.spawn(|| {
            while let Some((_, note)) = noted.blocking_recv() {
                if matches!(note, Note::Ended(_)) {
                    writer.note(json!({"progress": progress.mirror()}));
                }
                if let Some(wire) = note_to_wire(&note) {
                    writer.note(wire);
                }
            }
        });
        let progress_writer = writer.clone();
        let progress = &progress;
        scope.spawn(move || report_progress(progress, &progress_writer, &finishing));
        worker::run(&work);
        drop(work);
        drop(finished);
    });
    request.done(json!({}));
}

fn report_progress(progress: &Progress, writer: &helper_child::Writer, finishing: &Receiver<()>) {
    let mut sent = Mirror::default();
    while let Err(RecvTimeoutError::Timeout) = finishing.recv_timeout(PROGRESS_EVERY) {
        let now = progress.mirror();
        if now != sent {
            writer.note(json!({"progress": now}));
            sent = now;
        }
    }
}

struct Steering {
    stop: StopFlag,
    pause: PauseGate,
    answers: Sender<Answer>,
}

impl Steering {
    fn follow(self, told: &Receiver<Value>) {
        let mut answers = Some(self.answers);
        for tell in told {
            if tell["cancel"].as_bool() == Some(true) {
                self.stop.set();
                answers = None;
                self.pause.wake();
            } else if let Some(paused) = tell["pause"].as_bool() {
                if paused {
                    self.pause.pause();
                } else {
                    self.pause.resume();
                }
            } else if let (Some(answer), Some(sender)) =
                (answer_from_wire(&tell["answer"]), answers.as_ref())
            {
                sender.send(answer).ok();
            }
        }
    }
}
