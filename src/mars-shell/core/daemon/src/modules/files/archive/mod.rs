pub(crate) mod child;
pub(crate) mod index;
mod names;
pub(crate) mod password;
pub(crate) mod path;
pub(crate) mod rebuild;
mod sevenzip;
pub(crate) mod unlocked;
pub(crate) mod unpack;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::task::{AbortHandle, JoinSet};

use super::Done;
use super::listing::Listing;
use super::mime::MimeDb;
use crate::mailbox::Reply as CmdReply;
use crate::util::helper::{Call, Failure, Helper, Reply, wire_path};
pub(crate) use index::Index;
use password::{Lock, Prompter, Waiting};
pub(crate) use path::Inside;
use unlocked::{Identity, Unlocked};

const EXITS_WITH_THE_CALL: Duration = Duration::ZERO;
const ENCRYPTED: &str = "encrypted";

pub(super) enum Step {
    Read {
        format: String,
        entries: Vec<Value>,
        fraction: f64,
        call: Box<Call>,
    },
    Listed(Result<Value, Failure>),
}

enum State {
    Loading { fraction: f64, index: Index },
    Ready(Index),
    Failed(Failure),
}

impl State {
    fn loading() -> State {
        State::Loading {
            fraction: 0.0,
            index: Index::new(""),
        }
    }
}

struct Opened {
    state: State,
    generation: u64,
    reading: Option<AbortHandle>,
    folders: HashMap<PathBuf, (String, u64)>,
    lock: Lock,
    identity: Option<Identity>,
}

impl Opened {
    fn remember_password(&self, unlocked: &Unlocked) {
        if let (Some(identity), Some(password)) = (self.identity, &self.lock.password) {
            unlocked.keep(identity, password);
        }
    }

    fn forget_password(&mut self, unlocked: &Unlocked) {
        if let Some(identity) = self.identity.take() {
            unlocked.forget(identity);
        }
    }
}

pub(super) struct Archives {
    open: HashMap<PathBuf, Opened>,
    generations: u64,
    prompter: Prompter,
    copies: PathBuf,
    unlocked: Unlocked,
}

pub(super) struct Shown {
    pub listing: Option<io::Result<Listing>>,
    pub place: Value,
}

fn unreadable(error: &impl ToString) -> Failure {
    Failure {
        code: "unreadable".into(),
        msg: error.to_string(),
    }
}

impl Archives {
    #[must_use]
    pub(super) fn new(prompter: Prompter, copies: PathBuf, unlocked: Unlocked) -> Archives {
        Archives {
            open: HashMap::new(),
            generations: 0,
            prompter,
            copies,
            unlocked,
        }
    }

    #[must_use]
    pub(super) fn copies(&self) -> &Path {
        &self.copies
    }

    #[must_use]
    pub(super) fn password_for(&self, path: &Path) -> Option<String> {
        self.open
            .iter()
            .find(|(archive, _)| path.starts_with(archive))
            .and_then(|(_, opened)| opened.lock.password.clone())
    }

    pub(super) fn wait_for_password(&mut self, path: PathBuf, reply: CmdReply) {
        let prompter = &self.prompter;
        let Some((archive, opened)) = self
            .open
            .iter_mut()
            .find(|(archive, _)| path.starts_with(archive))
        else {
            return reply.err(password::locked("The archive needs its password"));
        };
        opened
            .lock
            .ask(prompter, archive, Some(Waiting { path, reply }));
    }

    pub(super) fn unpacked(&mut self, path: &Path) {
        let prompter = &self.prompter;
        if let Some(opened) = self
            .open
            .iter_mut()
            .find(|(archive, _)| path.starts_with(archive))
            .map(|(_, opened)| opened)
            .filter(|opened| !matches!(opened.state, State::Failed(_)))
        {
            opened.lock.unlocked(prompter);
            opened.remember_password(&self.unlocked);
        }
    }

    #[must_use]
    pub(super) fn asks_in(&self, prompt: &str) -> bool {
        self.open.values().any(|opened| opened.lock.asks_in(prompt))
    }

    pub(super) fn answered(
        &mut self,
        prompt: &str,
        text: String,
        jobs: &mut JoinSet<Done>,
    ) -> Vec<Waiting> {
        let Some((archive, opened)) = self
            .open
            .iter_mut()
            .find(|(_, opened)| opened.lock.asks_in(prompt))
        else {
            return Vec::new();
        };
        let archive = archive.clone();
        let waiting = opened.lock.answered(&self.prompter, text);
        if matches!(&opened.state, State::Failed(failure) if failure.code == ENCRYPTED) {
            self.read(&archive, jobs);
        }
        waiting
    }

    pub(super) fn canceled(&mut self, prompt: &str) {
        let prompter = &self.prompter;
        if let Some(opened) = self
            .open
            .values_mut()
            .find(|opened| opened.lock.asks_in(prompt))
        {
            opened.lock.give_up(prompter, "No password was given");
        }
    }

    pub(super) fn follow(
        &mut self,
        folder: PathBuf,
        generation: u64,
        inside: Inside,
        jobs: &mut JoinSet<Done>,
    ) {
        for opened in self.open.values_mut() {
            opened.folders.remove(&folder);
        }
        let fresh = !self.open.contains_key(&inside.archive);
        let opened = self
            .open
            .entry(inside.archive.clone())
            .or_insert_with(|| Opened {
                state: State::loading(),
                generation: 0,
                reading: None,
                folders: HashMap::new(),
                lock: Lock::default(),
                identity: None,
            });
        opened.folders.insert(folder, (inside.inner, generation));
        if fresh {
            self.read(&inside.archive, jobs);
        }
    }

    pub(super) fn reread(&mut self, archive: &Path, jobs: &mut JoinSet<Done>) {
        if self.open.contains_key(archive) {
            self.read(archive, jobs);
        }
    }

    fn read(&mut self, archive: &Path, jobs: &mut JoinSet<Done>) {
        self.generations += 1;
        let generation = self.generations;
        let Some(opened) = self.open.get_mut(archive) else {
            return;
        };
        opened.generation = generation;
        opened.state = State::loading();
        opened.forget_password(&self.unlocked);
        let args = json!({"archive": wire_path(archive), "password": opened.lock.password});
        let called = Helper::spawn(EXITS_WITH_THE_CALL)
            .and_then(|helper| helper.call("archives.list", args));
        let archive = archive.to_path_buf();
        let reading = match called {
            Ok(call) => jobs.spawn(next_step(archive, generation, call)),
            Err(error) => jobs.spawn(async move {
                Done::ArchiveStep {
                    archive,
                    generation,
                    step: Step::Listed(Err(unreadable(&error))),
                }
            }),
        };
        if let Some(previous) = opened.reading.replace(reading) {
            previous.abort();
        }
    }

    pub(super) fn stepped(
        &mut self,
        archive: PathBuf,
        generation: u64,
        step: Step,
        jobs: &mut JoinSet<Done>,
    ) -> bool {
        let Some(opened) = self
            .open
            .get_mut(&archive)
            .filter(|opened| opened.generation == generation)
        else {
            return false;
        };
        let state = std::mem::replace(&mut opened.state, State::loading());
        opened.state = match (state, step) {
            (
                State::Loading { mut index, .. },
                Step::Read {
                    format,
                    entries,
                    fraction,
                    call,
                },
            ) => {
                if index.format.is_empty() {
                    index.format = format;
                }
                index.add_all(&entries);
                opened.reading = Some(jobs.spawn(next_step(archive, generation, *call)));
                State::Loading { fraction, index }
            }
            (State::Loading { index, .. }, Step::Listed(Ok(mut done))) => {
                opened.reading = None;
                opened.identity = serde_json::from_value(done["identity"].take()).ok();
                opened.lock.unlocked(&self.prompter);
                opened.remember_password(&self.unlocked);
                State::Ready(index)
            }
            (_, Step::Listed(Err(failure))) => {
                opened.reading = None;
                if failure.code == ENCRYPTED {
                    opened.lock.ask(&self.prompter, &archive, None);
                }
                State::Failed(failure)
            }
            (state, _) => state,
        };
        true
    }

    #[must_use]
    pub(super) fn shown(&self, archive: &Path, mime: &MimeDb) -> Vec<(PathBuf, u64, Shown)> {
        let Some(opened) = self.open.get(archive) else {
            return Vec::new();
        };
        opened
            .folders
            .iter()
            .map(|(folder, (inner, generation))| {
                let listing = match &opened.state {
                    State::Loading { index, .. } => index.listing(inner, mime).map(Ok),
                    State::Ready(index) => Some(
                        index
                            .listing(inner, mime)
                            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound)),
                    ),
                    State::Failed(failure) => Some(Err(io::Error::other(failure.msg.clone()))),
                };
                let shown = Shown {
                    listing,
                    place: place_of(archive, &opened.state),
                };
                (folder.clone(), *generation, shown)
            })
            .collect()
    }

    pub(super) fn keep_only(&mut self, still_open: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
        let mut dropped = Vec::new();
        self.open.retain(|archive, opened| {
            opened.folders.retain(|folder, _| still_open(folder));
            if !opened.folders.is_empty() {
                return true;
            }
            if let Some(reading) = opened.reading.take() {
                reading.abort();
            }
            opened
                .lock
                .give_up(&self.prompter, "The archive was closed");
            opened.forget_password(&self.unlocked);
            dropped.push(archive.clone());
            false
        });
        dropped
    }

    #[must_use]
    pub(super) fn archives(&self) -> Vec<PathBuf> {
        self.open.keys().cloned().collect()
    }
}

fn place_of(archive: &Path, state: &State) -> Value {
    let (loading, fraction, format, encrypted, skipped, error) = match state {
        State::Loading { fraction, .. } => (true, Some(*fraction), None, false, 0, None),
        State::Ready(index) => (
            false,
            None,
            Some(index.format.clone()),
            index.encrypted,
            index.skipped,
            None,
        ),
        State::Failed(failure) => (false, None, None, false, 0, Some(failure.code.clone())),
    };
    json!({
        "path": archive.to_string_lossy(),
        "format": format,
        "writable": format.as_deref().and_then(rebuild::Tool::for_format).is_some(),
        "loading": loading,
        "fraction": fraction,
        "encrypted": encrypted,
        "skipped": skipped,
        "error": error,
    })
}

async fn next_step(archive: PathBuf, generation: u64, mut call: Call) -> Done {
    let step = match call.next().await {
        Reply::Note(mut note) => Step::Read {
            format: note["format"].as_str().unwrap_or_default().to_string(),
            entries: match note["entries"].take() {
                Value::Array(entries) => entries,
                _ => Vec::new(),
            },
            fraction: note["fraction"].as_f64().unwrap_or(0.0),
            call: Box::new(call),
        },
        Reply::Done(done) => Step::Listed(Ok(done)),
        Reply::Failed(failure) => Step::Listed(Err(failure)),
        Reply::Gone => Step::Listed(Err(unreadable(&"The archive reader stopped"))),
    };
    Done::ArchiveStep {
        archive,
        generation,
        step,
    }
}
