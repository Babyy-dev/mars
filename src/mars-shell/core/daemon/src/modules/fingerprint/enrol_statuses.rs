use serde_json::{Value, json};

use super::fprintd::Status;

const STAGE_PASSED: &str = "enroll-stage-passed";
const COMPLETED: &str = "enroll-completed";
const INTERRUPTED: &str = "interrupted";
pub(super) const UNKNOWN_ERROR: &str = "enroll-unknown-error";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ScanType {
    #[default]
    Press,
    Swipe,
}

impl ScanType {
    #[must_use]
    pub(super) fn from_fprintd(scan_type: &str) -> ScanType {
        if scan_type == "swipe" {
            ScanType::Swipe
        } else {
            ScanType::Press
        }
    }

    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            ScanType::Press => "press",
            ScanType::Swipe => "swipe",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Failure {
    kind: String,
    title: &'static str,
    detail: &'static str,
    retry: bool,
}

impl Failure {
    pub(super) fn of(status: &str) -> Failure {
        let (title, detail, retry) = match status {
            "enroll-duplicate" => (
                "This finger is already added",
                "Try a finger you haven’t added yet.",
                true,
            ),
            "enroll-data-full" => (
                "The reader is full",
                "Remove a fingerprint to make room for this one.",
                false,
            ),
            "enroll-disconnected" => (
                "The reader was disconnected",
                "Connect it again, then try once more.",
                true,
            ),
            "enroll-failed" => (
                "Couldn’t add this finger",
                "The reader stopped after too many unclear touches.",
                true,
            ),
            _ => (
                "Couldn’t add this finger",
                "Something went wrong with the reader.",
                true,
            ),
        };
        Failure {
            kind: status.rsplit('-').next().unwrap_or(status).to_string(),
            title,
            detail,
            retry,
        }
    }

    pub(super) fn interrupted() -> Failure {
        Failure {
            kind: INTERRUPTED.to_string(),
            title: "Adding this finger stopped",
            detail: "Try once more.",
            retry: true,
        }
    }

    pub(super) fn to_json(&self) -> Value {
        json!({
            "kind": self.kind,
            "title": self.title,
            "detail": self.detail,
            "retry": self.retry,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Effect {
    Good,
    Bad(&'static str),
    Completed,
    Failed(Failure),
    Ignored,
}

fn hint(status: &str, scan: ScanType) -> Option<&'static str> {
    let swipe = scan == ScanType::Swipe;
    Some(match (status, swipe) {
        ("enroll-retry-scan", false) => "Lift, then touch again",
        ("enroll-retry-scan", true) => "Swipe again, the same way",
        ("enroll-swipe-too-short", _) => "Too short. Swipe the whole finger, tip to crease",
        ("enroll-finger-not-centered", false) => "Not centred. Move your finger slightly",
        ("enroll-finger-not-centered", true) => "Not centred. Swipe down the middle of the reader",
        ("enroll-remove-and-retry", _) => "Lift your finger, then touch again",
        ("enroll-too-fast", false) => "Too quick. Rest your finger a moment longer",
        ("enroll-too-fast", true) => "Too fast. Swipe a little slower",
        _ => return None,
    })
}

#[must_use]
pub(super) fn effect(status: &Status, scan: ScanType) -> Effect {
    match status.result.as_str() {
        STAGE_PASSED => Effect::Good,
        COMPLETED => Effect::Completed,
        other if status.done => Effect::Failed(Failure::of(other)),
        other => hint(other, scan).map_or(Effect::Ignored, Effect::Bad),
    }
}

#[must_use]
pub(super) fn ends_enrolment(status: &Status) -> bool {
    status.done || status.result == COMPLETED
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

    #[test]
    fn a_passed_stage_is_good_and_a_completed_one_ends_with_naming() {
        assert_eq!(
            effect(&status(STAGE_PASSED, false), ScanType::Press),
            Effect::Good
        );
        assert_eq!(
            effect(&status(COMPLETED, true), ScanType::Press),
            Effect::Completed
        );
    }

    #[test]
    fn retry_statuses_hint_by_scan_type() {
        let cases = [
            (
                "enroll-retry-scan",
                "Lift, then touch again",
                "Swipe again, the same way",
            ),
            (
                "enroll-swipe-too-short",
                "Too short. Swipe the whole finger, tip to crease",
                "Too short. Swipe the whole finger, tip to crease",
            ),
            (
                "enroll-finger-not-centered",
                "Not centred. Move your finger slightly",
                "Not centred. Swipe down the middle of the reader",
            ),
            (
                "enroll-remove-and-retry",
                "Lift your finger, then touch again",
                "Lift your finger, then touch again",
            ),
            (
                "enroll-too-fast",
                "Too quick. Rest your finger a moment longer",
                "Too fast. Swipe a little slower",
            ),
        ];
        for (result, press, swipe) in cases {
            assert_eq!(
                effect(&status(result, false), ScanType::Press),
                Effect::Bad(press)
            );
            assert_eq!(
                effect(&status(result, false), ScanType::Swipe),
                Effect::Bad(swipe)
            );
        }
    }

    #[test]
    fn done_statuses_fail_with_their_tail_as_the_kind() {
        let failure = |result: &str| match effect(&status(result, true), ScanType::Press) {
            Effect::Failed(failure) => failure,
            other => panic!("{result} gave {other:?}"),
        };
        let duplicate = failure("enroll-duplicate");
        assert_eq!(duplicate.kind, "duplicate");
        assert_eq!(duplicate.title, "This finger is already added");
        assert!(duplicate.retry);
        let full = failure("enroll-data-full");
        assert_eq!(full.kind, "full");
        assert!(!full.retry);
        assert_eq!(failure("enroll-disconnected").kind, "disconnected");
        assert_eq!(
            failure("enroll-failed").detail,
            "The reader stopped after too many unclear touches."
        );
        let other = failure("enroll-something-new");
        assert_eq!(other.detail, "Something went wrong with the reader.");
        assert!(other.retry);
    }

    #[test]
    fn an_unknown_status_that_isnt_done_is_ignored() {
        assert_eq!(
            effect(&status("enroll-something-new", false), ScanType::Press),
            Effect::Ignored
        );
    }

    #[test]
    fn an_ended_signal_stream_is_an_interruption_with_a_retry() {
        let interrupted = Failure::interrupted();
        assert_eq!(
            interrupted.to_json(),
            json!({"kind": "interrupted", "title": "Adding this finger stopped",
                   "detail": "Try once more.", "retry": true})
        );
    }
}
