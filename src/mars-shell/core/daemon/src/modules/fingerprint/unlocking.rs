use std::path::{Path, PathBuf};

use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;
use tokio::task::{self, JoinHandle};

use super::choices;
use super::heard::{Heard, Told, UnlockFacts};
use super::lid::LidSwitch;
use super::unlock::{self, NO_MATCH, RESTED, Reading, UnlockShown, UnlockState};
use crate::module::Ctx;
use crate::modules::theme::trial::SettingsFiles;
use crate::util::lid;
use crate::util::send_if_listening;

const MOST_MISSES: u32 = 10;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Said {
    Matched,
    Missed(&'static str),
}

pub(super) struct Wanting<'owner> {
    pub(super) root: &'owner Path,
    pub(super) files: &'owner SettingsFiles,
    pub(super) heard: &'owner UnboundedSender<Heard>,
}

#[derive(Default)]
pub(super) struct Unlocking {
    shown: UnlockShown,
    run: u64,
    first_run_of_lock: u64,
    task: Option<JoinHandle<()>>,
    awaiting_fprintd: Option<JoinHandle<()>>,
    preparing: bool,
    misses: u32,
    matched: bool,
    lid: Option<LidSwitch>,
}

impl Unlocking {
    #[must_use]
    pub(super) fn to_json(&self) -> Value {
        self.shown.to_json()
    }

    #[must_use]
    pub(super) fn lid(&self) -> Option<&LidSwitch> {
        self.lid.as_ref()
    }

    #[must_use]
    pub(super) fn is_current(&self, run: u64) -> bool {
        run == self.run
    }

    #[must_use]
    pub(super) fn rests_on_the_lid(&self) -> bool {
        self.task.is_none() && self.shown.state == UnlockState::NoReader && self.lid.is_some()
    }

    pub(super) fn stop(&mut self, state: UnlockState) {
        self.rest(state);
        self.lid = None;
    }

    pub(super) fn rest(&mut self, state: UnlockState) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
        self.stop_awaiting_fprintd();
        self.preparing = false;
        self.run += 1;
        self.shown = UnlockShown::of(state);
    }

    pub(super) fn lock_ended(&mut self) {
        self.run += 1;
        self.first_run_of_lock = self.run;
        self.misses = 0;
        self.matched = false;
    }

    pub(super) fn prompt_shown_again(&mut self) {
        self.matched = false;
    }

    pub(super) fn missed_after_its_run(&mut self, run: u64) -> Option<Said> {
        if run < self.first_run_of_lock || self.rested() {
            return None;
        }
        self.misses += 1;
        self.rested().then(|| self.rest_after_misses())
    }

    fn rested(&self) -> bool {
        self.misses >= MOST_MISSES
    }

    pub(super) fn stop_following_the_lid(&mut self) {
        self.lid = None;
    }

    pub(super) fn want(&mut self, ctx: &Ctx, wanting: &Wanting<'_>) {
        if self.task.is_some() || self.preparing || self.matched {
            return;
        }
        if self.rested() {
            self.shown = UnlockShown::of(UnlockState::Rested);
            return;
        }
        self.prepare(ctx, wanting);
    }

    fn prepare(&mut self, ctx: &Ctx, wanting: &Wanting<'_>) {
        self.stop_awaiting_fprintd();
        self.preparing = true;
        let run = self.run;
        let root: PathBuf = wanting.root.to_path_buf();
        let files = wanting.files.clone();
        let heard = wanting.heard.clone();
        let lid_wanted = self.lid.is_none();
        ctx.spawn(async move {
            let facts = task::spawn_blocking(move || facts(&root, &files, lid_wanted))
                .await
                .unwrap_or_else(|error| {
                    log::warn!("fingerprint: reading the unlock switch and the lid: {error}");
                    UnlockFacts::unread()
                });
            send_if_listening(&heard, Heard::UnlockReady { run, facts });
        });
    }

    pub(super) fn ready(&mut self, ctx: &Ctx, heard: &UnboundedSender<Heard>, facts: UnlockFacts) {
        self.preparing = false;
        if !facts.switched_on {
            self.shown = UnlockShown::of(UnlockState::SwitchedOff);
            return;
        }
        if self.lid.is_none() {
            self.lid = facts.lid;
        }
        if facts.lid_shut {
            self.shown = UnlockShown::of(UnlockState::NoReader);
            return;
        }
        let told = Told {
            generation: self.run,
            heard: heard.clone(),
        };
        self.task = Some(ctx.spawn(unlock::watch(told)));
    }

    pub(super) fn heard(&mut self, reading: Reading) -> Option<Said> {
        self.shown = self.shown.after(reading);
        match reading {
            Reading::Waiting | Reading::Present(_) => None,
            Reading::Missed => Some(self.missed()),
            Reading::Matched => {
                self.task = None;
                self.matched = true;
                Some(Said::Matched)
            }
            Reading::NoReader => {
                self.awaiting_fprintd = self.task.take();
                None
            }
            Reading::NoPrints => {
                self.task = None;
                None
            }
        }
    }

    fn missed(&mut self) -> Said {
        self.misses += 1;
        if !self.rested() {
            return Said::Missed(NO_MATCH);
        }
        self.rest_after_misses()
    }

    fn rest_after_misses(&mut self) -> Said {
        self.rest(UnlockState::Rested);
        Said::Missed(RESTED)
    }

    fn stop_awaiting_fprintd(&mut self) {
        if let Some(awaiting) = self.awaiting_fprintd.take() {
            awaiting.abort();
        }
    }
}

fn facts(root: &Path, files: &SettingsFiles, lid_wanted: bool) -> UnlockFacts {
    let switched_on = choices::read(files).unlock;
    let lid = (switched_on && lid_wanted)
        .then(|| LidSwitch::open(root))
        .flatten();
    UnlockFacts {
        switched_on,
        lid_shut: lid::is_shut(root),
        lid,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn missed_in_this_run(unlocking: &mut Unlocking, times: u32) {
        for _ in 0..times {
            unlocking.heard(Reading::Missed);
        }
    }

    #[test]
    fn a_miss_from_the_last_lock_counts_nothing_in_the_next() {
        let mut unlocking = Unlocking::default();
        missed_in_this_run(&mut unlocking, MOST_MISSES - 1);
        let last_locks_run = unlocking.run;
        unlocking.lock_ended();
        for _ in 0..MOST_MISSES {
            assert_eq!(unlocking.missed_after_its_run(last_locks_run), None);
        }
        missed_in_this_run(&mut unlocking, MOST_MISSES - 1);
        assert_ne!(unlocking.to_json()["state"], "rested");
    }

    #[test]
    fn a_late_miss_that_reaches_the_limit_rests_the_reader() {
        let mut unlocking = Unlocking::default();
        missed_in_this_run(&mut unlocking, MOST_MISSES - 1);
        let ended_run = unlocking.run;
        unlocking.rest(UnlockState::Off);
        assert_eq!(
            unlocking.missed_after_its_run(ended_run),
            Some(Said::Missed(RESTED))
        );
        assert_eq!(
            unlocking.to_json(),
            json!({"state": "rested", "reading": false})
        );
        assert_eq!(unlocking.missed_after_its_run(ended_run), None);
    }
}
