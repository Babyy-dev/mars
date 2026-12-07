use serde_json::{Value, json};
use tokio::sync::oneshot;

use super::enrol_statuses::{Effect, Failure, ScanType, UNKNOWN_ERROR, effect};
use super::fprintd::Status;
use super::prints::{Prints, Slot};
use crate::mailbox::{CmdError, Reply};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Starting,
    Authorizing,
    Scanning,
    Naming,
    Failed,
}

impl Phase {
    fn as_str(self) -> &'static str {
        match self {
            Phase::Starting => "starting",
            Phase::Authorizing => "authorizing",
            Phase::Scanning => "scanning",
            Phase::Naming => "naming",
            Phase::Failed => "failed",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Claimed {
    pub(super) slot: Slot,
    pub(super) scan: ScanType,
    pub(super) touches: Option<u32>,
}

pub(super) enum EnrolNews {
    Claimed { claimed: Claimed, reply: Reply },
    Refused { error: CmdError, reply: Reply },
    StartFailed { error: CmdError, reply: Reply },
    Scanning,
    Dismissed,
    Status(Status),
    Present(bool),
    Failed(Failure),
}

pub(super) enum Outcome {
    Nothing,
    Touched {
        good: bool,
        hint: Option<&'static str>,
    },
    Completed(Slot),
    Ended,
    Answer {
        reply: Reply,
        answer: Result<Value, CmdError>,
    },
}

pub(super) struct Enrol {
    pub(super) generation: u64,
    phase: Phase,
    claimed: Option<Claimed>,
    done: u32,
    hint: Option<&'static str>,
    reading: bool,
    failure: Option<Failure>,
    _stop: oneshot::Sender<()>,
}

impl Enrol {
    #[must_use]
    pub(super) fn starting(generation: u64, stop: oneshot::Sender<()>) -> Enrol {
        Enrol {
            generation,
            phase: Phase::Starting,
            claimed: None,
            done: 0,
            hint: None,
            reading: false,
            failure: None,
            _stop: stop,
        }
    }

    #[must_use]
    pub(super) fn holds_reader(&self) -> bool {
        matches!(
            self.phase,
            Phase::Starting | Phase::Authorizing | Phase::Scanning
        )
    }

    #[must_use]
    pub(super) fn shows_failure(&self) -> bool {
        self.phase == Phase::Failed
    }

    #[must_use]
    pub(super) fn naming(&self) -> Option<Slot> {
        let claimed = self.claimed?;
        (self.phase == Phase::Naming).then_some(claimed.slot)
    }

    #[must_use]
    pub(super) fn to_json(&self, prints: &Prints) -> Value {
        json!({
            "phase": self.phase.as_str(),
            "slot": self.claimed.map(|claimed| claimed.slot.name()),
            "default_name": self.claimed.map(|claimed| prints.default_name(claimed.slot)),
            "done": self.done,
            "touches": self.claimed.and_then(|claimed| claimed.touches),
            "hint": self.hint,
            "reading": self.reading,
            "failure": self.failure.as_ref().map(Failure::to_json),
        })
    }

    pub(super) fn heard(&mut self, news: EnrolNews) -> Outcome {
        match news {
            EnrolNews::Claimed { claimed, reply } => {
                self.claimed = Some(claimed);
                self.phase = Phase::Authorizing;
                Outcome::Answer {
                    reply,
                    answer: Ok(json!({})),
                }
            }
            EnrolNews::Refused { error, reply } => Outcome::Answer {
                reply,
                answer: Err(error),
            },
            EnrolNews::StartFailed { error, reply } => {
                self.failed(Failure::of(UNKNOWN_ERROR));
                Outcome::Answer {
                    reply,
                    answer: Err(error),
                }
            }
            EnrolNews::Scanning => {
                self.phase = Phase::Scanning;
                Outcome::Nothing
            }
            EnrolNews::Dismissed => Outcome::Ended,
            EnrolNews::Present(present) => {
                self.reading = present && self.phase == Phase::Scanning;
                Outcome::Nothing
            }
            EnrolNews::Failed(failure) => self.failed(failure),
            EnrolNews::Status(status) => self.took(&status),
        }
    }

    fn took(&mut self, status: &Status) -> Outcome {
        let Some(claimed) = self.claimed else {
            return Outcome::Nothing;
        };
        match effect(status, claimed.scan) {
            Effect::Good => {
                self.done += 1;
                self.hint = None;
                Outcome::Touched {
                    good: true,
                    hint: None,
                }
            }
            Effect::Bad(hint) => {
                self.hint = Some(hint);
                Outcome::Touched {
                    good: false,
                    hint: Some(hint),
                }
            }
            Effect::Completed => {
                self.phase = Phase::Naming;
                self.done = claimed
                    .touches
                    .map_or(self.done, |touches| touches.max(self.done));
                self.hint = None;
                self.reading = false;
                Outcome::Completed(claimed.slot)
            }
            Effect::Failed(failure) => self.failed(failure),
            Effect::Ignored => {
                log::info!("fingerprint: fprintd said {} while adding", status.result);
                Outcome::Nothing
            }
        }
    }

    fn failed(&mut self, failure: Failure) -> Outcome {
        if !self.holds_reader() {
            return Outcome::Nothing;
        }
        self.phase = Phase::Failed;
        self.failure = Some(failure);
        self.hint = None;
        self.reading = false;
        Outcome::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(result: &str, done: bool) -> Status {
        Status {
            result: result.to_string(),
            done,
        }
    }

    fn claimed(enrol: &mut Enrol, touches: Option<u32>) {
        let (reply, _answer) = Reply::local();
        enrol.heard(EnrolNews::Claimed {
            claimed: Claimed {
                slot: Slot::named("left-index-finger").unwrap(),
                scan: ScanType::Press,
                touches,
            },
            reply,
        });
    }

    #[test]
    fn an_enrol_shows_starting_with_nothing_known_until_the_claim_lands() {
        let (stop, _stopped) = oneshot::channel();
        let mut enrol = Enrol::starting(1, stop);
        assert!(enrol.holds_reader());
        assert_eq!(
            enrol.to_json(&Prints::default()),
            json!({"phase": "starting", "slot": null, "default_name": null, "done": 0,
                   "touches": null, "hint": null, "reading": false, "failure": null})
        );
        claimed(&mut enrol, None);
        let shown = enrol.to_json(&Prints::default());
        assert_eq!(shown["phase"], "authorizing");
        assert_eq!(shown["slot"], "left-index-finger");
        assert_eq!(shown["touches"], Value::Null);
    }

    #[test]
    fn touches_count_up_and_a_failure_stops_the_enrolment() {
        let (stop, _stopped) = oneshot::channel();
        let mut enrol = Enrol::starting(1, stop);
        claimed(&mut enrol, Some(3));
        enrol.heard(EnrolNews::Scanning);
        enrol.heard(EnrolNews::Status(status("enroll-stage-passed", false)));
        enrol.heard(EnrolNews::Status(status("enroll-too-fast", false)));
        let shown = enrol.to_json(&Prints::default());
        assert_eq!(shown["phase"], "scanning");
        assert_eq!(shown["default_name"], "Fingerprint 1");
        assert_eq!(shown["done"], 1);
        assert_eq!(shown["touches"], 3);
        assert_eq!(shown["hint"], "Too quick. Rest your finger a moment longer");
        enrol.heard(EnrolNews::Status(status("enroll-duplicate", true)));
        let failed = enrol.to_json(&Prints::default());
        assert_eq!(failed["phase"], "failed");
        assert_eq!(failed["failure"]["kind"], "duplicate");
        assert!(!enrol.holds_reader());
        assert!(matches!(
            enrol.heard(EnrolNews::Failed(Failure::interrupted())),
            Outcome::Nothing
        ));
        assert_eq!(
            enrol.to_json(&Prints::default())["failure"]["kind"],
            "duplicate"
        );
    }

    #[test]
    fn completing_with_unknown_touches_keeps_the_count_of_good_ones() {
        let (stop, _stopped) = oneshot::channel();
        let mut enrol = Enrol::starting(1, stop);
        claimed(&mut enrol, None);
        enrol.heard(EnrolNews::Scanning);
        enrol.heard(EnrolNews::Status(status("enroll-stage-passed", false)));
        enrol.heard(EnrolNews::Status(status("enroll-completed", true)));
        let shown = enrol.to_json(&Prints::default());
        assert_eq!(shown["phase"], "naming");
        assert_eq!(shown["done"], 1);
    }

    #[test]
    fn a_start_that_took_too_long_shows_a_failure_and_answers_the_error() {
        let (stop, _stopped) = oneshot::channel();
        let mut enrol = Enrol::starting(1, stop);
        let (reply, _answer) = Reply::local();
        let outcome = enrol.heard(EnrolNews::StartFailed {
            error: CmdError::unavailable("too slow".into()),
            reply,
        });
        assert!(matches!(outcome, Outcome::Answer { answer: Err(_), .. }));
        assert!(enrol.shows_failure());
        assert!(!enrol.holds_reader());
        assert_eq!(
            enrol.to_json(&Prints::default())["failure"]["kind"],
            "error"
        );
    }
}
