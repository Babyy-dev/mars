use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::job::{Answer, JobId, Request};
use super::journal;
use super::progress::{Mirror, Progress};
use super::undo::UndoPlan;
use super::work::{Controls, Note, Work};
use super::worker;
use crate::util::helper_child;
use crate::util::jobs::{PauseGate, StopFlag, StopOnDrop};
use crate::util::wire_path::{self, StoredPath};

const PROGRESS_EVERY: Duration = Duration::from_millis(250);

#[derive(Serialize, Deserialize)]
pub(super) struct JobOrder<'a> {
    pub id: JobId,
    pub request: Cow<'a, Request>,
    pub journal: Option<(StoredPath, f64)>,
    pub undoing: Option<Cow<'a, UndoPlan>>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ChildNote {
    Progress(Mirror),
    Note(Note),
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Steer {
    Cancel,
    Pause(bool),
    Answer(Answer),
}

#[derive(Serialize, Deserialize)]
pub(super) struct PartsOrder {
    pub job: JobId,
    #[serde(with = "wire_path::many")]
    pub folders: Vec<PathBuf>,
}

pub(crate) fn run_job(mut request: helper_child::Request) {
    let Ok(order) = serde_json::from_value::<JobOrder>(request.args.take()) else {
        return request.fail("bad_request", "not a job this helper runs");
    };
    if !order.request.kind.can_run_in_a_job_child() {
        return request.fail("bad_request", "not a job this helper runs");
    }
    let stop = StopOnDrop::default();
    let pause = PauseGate::default();
    let (answers, answered) = mpsc::channel();
    let (notes, mut noted) = tokio::sync::mpsc::unbounded_channel();
    let progress = Arc::new(Progress::default());
    let work = Work::new(
        order.id,
        order.request.into_owned(),
        Arc::clone(&progress),
        Controls {
            stop: stop.flag(),
            pause: pause.clone(),
            answers: answered,
            notes,
        },
    );
    let journal = order
        .journal
        .map(|(folder, started)| (PathBuf::from(folder), started));
    let work = work.for_job(
        journal,
        order.undoing.map(|plan| Arc::new(plan.into_owned())),
    );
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
                    told(&writer, &ChildNote::Progress(progress.mirror()));
                }
                told(&writer, &ChildNote::Note(note));
            }
        });
        let progress_writer = writer.clone();
        let progress = &progress;
        scope.spawn(move || report_progress(progress, &progress_writer, &finishing));
        worker::run(&work);
        drop(work);
        drop(finished);
    });
    request.done(Value::Object(serde_json::Map::new()));
}

fn told(writer: &helper_child::Writer, note: &ChildNote) {
    if let Ok(wire) = serde_json::to_value(note) {
        writer.note(wire);
    }
}

fn report_progress(progress: &Progress, writer: &helper_child::Writer, finishing: &Receiver<()>) {
    let mut sent = Mirror::default();
    while let Err(RecvTimeoutError::Timeout) = finishing.recv_timeout(PROGRESS_EVERY) {
        let now = progress.mirror();
        if now != sent {
            told(writer, &ChildNote::Progress(now.clone()));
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
        for steer in told
            .iter()
            .filter_map(|tell| serde_json::from_value(tell).ok())
        {
            match steer {
                Steer::Cancel => {
                    self.stop.set();
                    answers = None;
                    self.pause.wake();
                }
                Steer::Pause(true) => self.pause.pause(),
                Steer::Pause(false) => self.pause.resume(),
                Steer::Answer(answer) => {
                    if let Some(sender) = &answers {
                        sender.send(answer).ok();
                    }
                }
            }
        }
    }
}

pub(crate) fn run_remove_parts(mut request: helper_child::Request) {
    let Ok(order) = serde_json::from_value::<PartsOrder>(request.args.take()) else {
        return request.fail("bad_request", "no job or folders");
    };
    let problems = journal::parts_removed(&order.folders, order.job.0);
    match serde_json::to_value(problems) {
        Ok(answer) => request.done(answer),
        Err(error) => request.fail("failed", &error.to_string()),
    }
}
