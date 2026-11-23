use std::cell::{Cell, RefCell};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Receiver;

use serde_json::Value;

use tokio::runtime::Handle;
use tokio::sync::mpsc::UnboundedSender;

use super::super::files::archive::unlocked::Unlocked;
use super::super::files::mime::MimeDb;
use super::clash_list::{self, Answers, Clash};
use super::job::{Answer, Halt, ItemError, JobId, Phase, Problem, Request};
use super::journal::Journal;
use super::progress::Progress;
use super::undo::{UndoPlan, Undoable};
use crate::util::jobs::{PauseGate, StopFlag};
use crate::util::send_if_listening;

#[derive(Debug)]
pub(super) enum Note {
    Entered(Phase),
    Asking {
        clashes: usize,
        msg: String,
        rows: Vec<Value>,
    },
    Problem(Problem),
    LeftInBoth(PathBuf),
    Undoable(Undoable),
    Password {
        archive: PathBuf,
    },
    PasswordTaken,
    Ended(End),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    Done,
    Halted(Halt),
}

pub(super) struct Work {
    pub id: JobId,
    pub request: Request,
    pub progress: Arc<Progress>,
    stop: StopFlag,
    pause: PauseGate,
    answers: Receiver<Answer>,
    notes: UnboundedSender<(JobId, Note)>,
    problems: Cell<usize>,
    journaling: Option<(PathBuf, f64)>,
    journal: RefCell<Option<Journal>>,
    pub undoing: Option<Arc<UndoPlan>>,
    pub runtime: Option<Handle>,
    pub unlocked: Unlocked,
}

pub(super) struct Controls {
    pub stop: StopFlag,
    pub pause: PauseGate,
    pub answers: Receiver<Answer>,
    pub notes: UnboundedSender<(JobId, Note)>,
}

impl Work {
    #[must_use]
    pub(super) fn new(
        id: JobId,
        request: Request,
        progress: Arc<Progress>,
        controls: Controls,
    ) -> Work {
        Work {
            id,
            request,
            progress,
            stop: controls.stop,
            pause: controls.pause,
            answers: controls.answers,
            notes: controls.notes,
            problems: Cell::new(0),
            journaling: None,
            journal: RefCell::new(None),
            undoing: None,
            runtime: None,
            unlocked: Unlocked::default(),
        }
    }

    #[must_use]
    pub(super) fn journaled(mut self, folder: PathBuf, started: f64) -> Work {
        self.journaling = Some((folder, started));
        self
    }

    #[must_use]
    pub(super) fn with_runtime(mut self, runtime: Handle) -> Work {
        self.runtime = Some(runtime);
        self
    }

    #[must_use]
    pub(super) fn unlocking_with(mut self, unlocked: Unlocked) -> Work {
        self.unlocked = unlocked;
        self
    }

    #[must_use]
    pub(super) fn undoing(mut self, plan: Arc<UndoPlan>) -> Work {
        self.undoing = Some(plan);
        self
    }

    pub(super) fn begin_journal(&self) {
        let Some((folder, started)) = &self.journaling else {
            return;
        };
        match Journal::begin(folder, self.id, &self.request, *started) {
            Ok(journal) => *self.journal.borrow_mut() = Some(journal),
            Err(error) => self.journal_failed(&error),
        }
    }

    pub(super) fn journal_finished(&self, source: &Path) {
        self.journal_write(|journal| journal.finished(source));
    }

    pub(super) fn journal_temp_folder(&self, folder: &Path) {
        self.journal_write(|journal| journal.temp_folder(folder));
    }

    pub(super) fn end_journal(&self) {
        if let Some(journal) = self.journal.borrow_mut().take()
            && let Err(error) = journal.end()
        {
            self.journal_failed(&error);
        }
    }

    fn journal_write(&self, write: impl FnOnce(&mut Journal) -> io::Result<()>) {
        let mut journal = self.journal.borrow_mut();
        let Some(open) = journal.as_mut() else {
            return;
        };
        if let Err(error) = write(open) {
            *journal = None;
            drop(journal);
            self.journal_failed(&error);
        }
    }

    fn journal_failed(&self, error: &io::Error) {
        let folder = self.journaling.as_ref().map(|(folder, _)| folder.as_path());
        self.send(Note::Problem(Problem {
            path: folder.unwrap_or(Path::new("/")).to_path_buf(),
            code: "failed",
            msg: format!("Its progress can't be kept for a restart: {error}"),
        }));
    }

    pub(super) fn undoable(&self, item: Undoable) {
        self.send(Note::Undoable(item));
    }

    pub(super) fn checkpoint(&self) -> Result<(), Halt> {
        self.pause.wait_while_paused(&self.stop);
        if self.stop.is_set() {
            return Err(Halt::Canceled);
        }
        Ok(())
    }

    pub(super) fn enter(&self, phase: Phase) {
        self.send(Note::Entered(phase));
    }

    pub(super) fn end(&self, end: End) {
        self.send(Note::Ended(end));
    }

    pub(super) fn answer_to(&self, clashes: &[Clash]) -> Result<Answers, Halt> {
        self.answer_shown(clashes, clashes)
    }

    pub(super) fn answer_shown(&self, clashes: &[Clash], shown: &[Clash]) -> Result<Answers, Halt> {
        self.send(Note::Asking {
            clashes: shown.len(),
            msg: clash_list::ask_message(shown),
            rows: clash_list::rows(shown, &MimeDb::load()),
        });
        let answer = self.answers.recv().map_err(|_| Halt::Canceled)?;
        self.checkpoint()?;
        Ok(match answer {
            Answer::All(answer) => Answers::all(Some(answer)),
            Answer::Each(ticks) => Answers::each(clashes, &ticks),
            Answer::Password(_) => Answers::all(None),
        })
    }

    pub(super) fn password(&self, archive: &Path) -> Result<Option<String>, Halt> {
        self.send(Note::Password {
            archive: archive.to_path_buf(),
        });
        loop {
            match self.answers.recv().map_err(|_| Halt::Canceled)? {
                Answer::Password(text) => {
                    self.checkpoint()?;
                    return Ok(text);
                }
                Answer::All(_) | Answer::Each(_) => {}
            }
        }
    }

    pub(super) fn password_taken(&self) {
        self.send(Note::PasswordTaken);
    }

    pub(super) fn problem(&self, path: &Path, code: &'static str, msg: String) {
        self.problems.set(self.problems.get() + 1);
        self.send(Note::Problem(Problem {
            path: path.to_path_buf(),
            code,
            msg,
        }));
    }

    pub(super) fn noted(&self, path: &Path, outcome: Result<(), ItemError>) -> Result<(), Halt> {
        match outcome {
            Ok(()) => Ok(()),
            Err(ItemError::Halt(halt)) => Err(halt),
            Err(ItemError::Problem { code, error }) => {
                self.problem(path, code, error.to_string());
                Ok(())
            }
        }
    }

    #[must_use]
    pub(super) fn problem_count(&self) -> usize {
        self.problems.get()
    }

    pub(super) fn left_in_both(&self, path: &Path) {
        self.send(Note::LeftInBoth(path.to_path_buf()));
    }

    fn send(&self, note: Note) {
        send_if_listening(&self.notes, (self.id, note));
    }
}
