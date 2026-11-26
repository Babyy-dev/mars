use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::end_note;
use super::helped::{self, Helped};
use super::job::{Answer, ClashAnswer, JobId, JobKind, Phase, Problem, Request, Settled};
use super::lane::Lane;
use super::progress::{Progress, Rate, Snapshot};
use super::summary::Active;
use super::undo::{UndoPlan, Undoable};
use crate::util::arrivals::Arrival;
use crate::util::jobs::{PauseGate, StopOnDrop};
use crate::util::wire_path::wire_path;

const SHOWN_SOURCES: usize = 3;
const SHOWN_PROBLEMS: usize = 50;
const STALLED_AFTER: Duration = Duration::from_secs(15);
const SWEEPING: &str = "Its unfinished pieces are still being removed";
const REWRITTEN: &str = "The archive was already rewritten, so it isn't tried again";

pub(super) struct Control {
    pub owner: StopOnDrop,
    pub pause: PauseGate,
    pub answers: Option<Sender<Answer>>,
    pub helper: Option<Helped>,
}

impl Control {
    pub(super) fn cancel(&mut self, stalled: bool) {
        self.owner.flag().set();
        self.answers = None;
        self.pause.wake();
        if let Some(helper) = &self.helper {
            helper.cancel(stalled);
        }
    }

    pub(super) fn set_paused(&self, paused: bool) {
        if paused {
            self.pause.pause();
        } else {
            self.pause.resume();
        }
        if let Some(helper) = &self.helper {
            helper.tell(json!({ "pause": paused }));
        }
    }

    #[must_use]
    pub(super) fn answer(&self, answer: Answer) -> bool {
        match (&self.helper, &self.answers) {
            (Some(helper), _) => {
                helper.tell(json!({"answer": helped::answer_wire(&answer)}));
                true
            }
            (None, Some(answers)) => answers.send(answer).is_ok(),
            (None, None) => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Asks {
    Window,
    Nobody,
}

pub(super) struct Job {
    pub id: JobId,
    pub request: Request,
    pub lane: Option<Lane>,
    pub phase: Phase,
    pub paused: bool,
    pub forced: bool,
    pub waits_for: Option<JobId>,
    pub progress: Arc<Progress>,
    pub shown: Snapshot,
    pub scanned: bool,
    pub rate: Option<Rate>,
    pub clashes: usize,
    pub clash_msg: String,
    pub clash_rows: Vec<Value>,
    pub password_prompt: Option<(String, u64)>,
    pub asks: Asks,
    pub problems: Vec<Problem>,
    pub left_in_both: Vec<PathBuf>,
    pub started: f64,
    pub ended: Option<f64>,
    pub ended_at: Option<Instant>,
    pub control: Option<Control>,
    pub place: Option<PathBuf>,
    pub undoable: Vec<Undoable>,
    pub undoing: Option<Arc<UndoPlan>>,
    pub settled: HashMap<PathBuf, Settled>,
    pub unswept: Vec<PathBuf>,
}

impl Job {
    #[must_use]
    pub(super) fn new(id: JobId, request: Request, lane: Option<Lane>, started: f64) -> Job {
        Job {
            id,
            request,
            lane,
            phase: Phase::Queued,
            paused: false,
            forced: false,
            waits_for: None,
            progress: Arc::default(),
            shown: Snapshot::default(),
            scanned: false,
            rate: None,
            clashes: 0,
            clash_msg: String::new(),
            clash_rows: Vec::new(),
            password_prompt: None,
            asks: Asks::Window,
            problems: Vec::new(),
            left_in_both: Vec::new(),
            started,
            ended: None,
            ended_at: None,
            control: None,
            place: None,
            undoable: Vec::new(),
            undoing: None,
            settled: HashMap::new(),
            unswept: Vec::new(),
        }
    }

    #[must_use]
    pub(super) fn kept_until_dismissed(&self) -> bool {
        !self.problems.is_empty() || !self.left_in_both.is_empty()
    }

    #[must_use]
    pub(super) fn can_retry(&self) -> bool {
        self.phase.is_over()
            && self.phase != Phase::Interrupted
            && (self.phase == Phase::Failed || self.problems.iter().any(Problem::is_a_failure))
            && self.has_something_to_rerun()
    }

    #[must_use]
    pub(super) fn sweeping(&self) -> bool {
        !self.unswept.is_empty()
    }

    #[must_use]
    pub(super) fn can_continue(&self) -> bool {
        self.phase == Phase::Interrupted
            && self.request.kind.continues_after_a_restart()
            && !self.sweeping()
            && self.has_something_to_rerun()
    }

    #[must_use]
    pub(super) fn rerun(&self) -> Request {
        let sources: Vec<PathBuf> = self
            .request
            .sources
            .iter()
            .filter(|source| !self.finished(source))
            .cloned()
            .collect();
        let mut partly_landed: Vec<Settled> = self
            .settled
            .values()
            .filter(|settled| settled.troubled && settled.landed.is_some())
            .cloned()
            .collect();
        partly_landed.extend(
            self.request
                .partly_landed
                .iter()
                .filter(|earlier| !self.settled.contains_key(&earlier.source))
                .cloned(),
        );
        Request {
            sources,
            partly_landed,
            retrying: true,
            on_clash: Some(ClashAnswer::Skip),
            ..self.request.clone()
        }
    }

    fn finished(&self, source: &Path) -> bool {
        self.settled
            .get(source)
            .is_some_and(|settled| !settled.troubled)
    }

    fn has_something_to_rerun(&self) -> bool {
        if self.rewrote_its_archive() {
            return false;
        }
        self.request.sources.is_empty()
            || self
                .request
                .sources
                .iter()
                .any(|source| !self.finished(source))
    }

    fn rewrote_its_archive(&self) -> bool {
        self.request.kind == JobKind::ArchiveEdit
            && self
                .settled
                .values()
                .any(|settled| settled.landed.is_some())
    }

    #[must_use]
    pub(super) fn why_it_waits(&self) -> Option<&'static str> {
        if self.sweeping() {
            return Some(SWEEPING);
        }
        let failed = self.problems.iter().any(Problem::is_a_failure);
        (failed && self.rewrote_its_archive()).then_some(REWRITTEN)
    }

    fn actions(&self, phase: Phase) -> &'static [&'static str] {
        match phase {
            Phase::Queued if self.waits_for.is_some() => &["start_now", "cancel"],
            Phase::Running => &["pause", "cancel"],
            Phase::Paused => &["resume", "cancel"],
            Phase::Interrupted if self.sweeping() => &[],
            Phase::Interrupted if self.can_continue() => &["continue", "discard"],
            Phase::Interrupted if self.request.kind.continues_after_a_restart() => &["discard"],
            _ if self.can_retry() => &["retry", "dismiss"],
            _ if phase.is_over() => &["dismiss"],
            _ => &["cancel"],
        }
    }

    #[must_use]
    pub(super) fn waits_for_the_user(&self) -> bool {
        self.phase.is_over() && (self.kept_until_dismissed() || self.phase == Phase::Interrupted)
    }

    #[must_use]
    pub(super) fn active(&self, now: Instant) -> Option<Active> {
        if self.phase.is_over() {
            return None;
        }
        let rate = self
            .rate
            .as_ref()
            .filter(|_| self.shown_phase(now) == Phase::Running);
        Some(Active {
            into: self.into()?,
            place: self.place.clone(),
            bytes_done: self.shown.bytes_done,
            bytes_total: self.shown.totals.map(|totals| totals.bytes),
            fraction: self.shown.fraction(),
            rate: rate.and_then(Rate::bytes_per_second),
            asking: self.phase == Phase::Asking,
        })
    }

    #[must_use]
    pub(super) fn arrival(&self) -> Option<Arrival> {
        self.control.as_ref()?;
        let (arriving, fraction) = self.progress.arriving()?;
        Some(Arrival {
            folder: arriving.folder,
            name: arriving.name,
            job: self.id.to_string(),
            fraction: (fraction * 100.0).round() / 100.0,
            total: arriving.total,
            merging: arriving.merging,
        })
    }

    #[must_use]
    pub(super) fn shown_phase(&self, now: Instant) -> Phase {
        if self.phase.is_over() || matches!(self.phase, Phase::Queued | Phase::Asking) {
            self.phase
        } else if self.paused {
            Phase::Paused
        } else if self.phase == Phase::Running && self.is_stalled(now) {
            Phase::Stalled
        } else {
            self.phase
        }
    }

    fn is_stalled(&self, now: Instant) -> bool {
        self.rate
            .as_ref()
            .is_some_and(|rate| rate.idle_for(now) >= STALLED_AFTER)
    }

    pub(super) fn refresh(&mut self, now: Instant) {
        self.shown = self.progress.snapshot(self.scanned);
        if !self.phase.moves_bytes() || self.paused {
            return;
        }
        let bytes = self.shown.bytes_done;
        self.rate
            .get_or_insert_with(|| Rate::starting(now, bytes))
            .note(bytes, now);
    }

    #[must_use]
    pub(super) fn row(
        &self,
        now: Instant,
        undo: Option<&str>,
        forever: Option<(&str, usize)>,
    ) -> Value {
        let phase = self.shown_phase(now);
        let totals = self.shown.totals;
        let moving = phase == Phase::Running;
        let rate = self.rate.as_ref().filter(|_| moving);
        let eta = rate.zip(totals).and_then(|(rate, totals)| {
            rate.eta(totals.bytes.saturating_sub(self.shown.bytes_done), now)
        });
        let ask = (phase == Phase::Asking)
            .then(|| json!({"kind": "clashes", "count": self.clashes, "msg": self.clash_msg}));
        json!({
            "id": self.id.to_string(),
            "kind": self.request.kind.as_str(),
            "phase": phase.as_str(),
            "window": self.request.window,
            "from": self.request.sources.first().and_then(|source| source.parent()).map(wire_path),
            "into": self.into().map(|into| wire_path(&into).into_owned()),
            "sources": self.request.sources.iter().take(SHOWN_SOURCES).map(|source| wire_path(source)).collect::<Vec<_>>(),
            "source_count": self.request.sources.len(),
            "current": self.shown.current.as_ref().filter(|_| !phase.is_over()),
            "items_done": self.shown.items_done,
            "items_total": totals.map(|totals| totals.items),
            "bytes_done": self.shown.bytes_done,
            "bytes_total": totals.map(|totals| totals.bytes),
            "fraction": self.shown.fraction(),
            "rate": rate.and_then(Rate::bytes_per_second).map(f64::round),
            "eta": eta.map(|eta| eta.as_secs_f64().round()),
            "waits_for": self.waits_for.filter(|_| phase == Phase::Queued).map(|job| job.to_string()),
            "ask": ask,
            "actions": self.actions(phase),
            "outcome": end_note::outcome(self),
            "problems": self.problems.iter().take(SHOWN_PROBLEMS).map(Problem::to_json).collect::<Vec<_>>(),
            "problems_more": self.problems.len().saturating_sub(SHOWN_PROBLEMS),
            "trashless": forever.map_or(0, |(_, count)| count),
            "left_in_both": self.left_in_both.iter().map(|path| wire_path(path)).collect::<Vec<_>>(),
            "undo": undo,
            "forever": forever.map(|(token, _)| token),
            "started": self.started,
            "ended": self.ended,
        })
    }

    fn into(&self) -> Option<PathBuf> {
        self.request
            .into
            .clone()
            .or_else(|| self.restoring_into())
            .or_else(|| {
                self.request
                    .sources
                    .first()
                    .and_then(|source| source.parent())
                    .map(PathBuf::from)
            })
    }

    fn restoring_into(&self) -> Option<PathBuf> {
        if self.request.kind != JobKind::Restore {
            return None;
        }
        self.clash_rows
            .iter()
            .filter_map(|row| row["into_path"].as_str())
            .filter_map(|path| Path::new(path).parent())
            .map(Path::to_path_buf)
            .reduce(|shared, folder| common_ancestor(&shared, &folder))
    }
}

fn common_ancestor(a: &Path, b: &Path) -> PathBuf {
    a.components()
        .zip(b.components())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x)
        .collect()
}
