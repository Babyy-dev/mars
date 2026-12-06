use std::fs;
use std::path::Path;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use serde::Deserialize;

const FAILED: &str = "failed";
const ON: &str = "on";
const REFUSED: i32 = 3;
const SET_UP_FAILED: i32 = 4;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum RootRun {
    Going(RunState),
    GaveUp { reason: String },
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct RunState {
    pub(crate) state: String,
    pub(crate) detail: String,
    pub(crate) stations: u32,
}

impl RunState {
    pub(crate) fn is_on(&self) -> bool {
        self.state == ON
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GaveUpWith {
    Refused,
    SetUpFailed,
}

impl GaveUpWith {
    pub(crate) fn from_exit_status(status: i32) -> Option<Self> {
        match status {
            REFUSED => Some(Self::Refused),
            SET_UP_FAILED => Some(Self::SetUpFailed),
            _ => None,
        }
    }

    pub(crate) fn unexplained(self) -> &'static str {
        match self {
            Self::Refused => "In use by another user",
            Self::SetUpFailed => "Couldn't set up the access point",
        }
    }
}

#[derive(Deserialize)]
struct StateFile {
    state: String,
    #[serde(default)]
    detail: String,
    #[serde(default)]
    stations: u32,
    #[serde(default)]
    since: f64,
    #[serde(default)]
    user: Option<String>,
}

pub(crate) fn read_since(path: &Path, user: &str, unit_started: SystemTime) -> Option<RootRun> {
    parse(&fs::read(path).ok()?, user, unit_started)
}

pub(crate) fn reason_since(path: &Path, user: &str, unit_started: SystemTime) -> Option<String> {
    match read_since(path, user, unit_started) {
        Some(RootRun::GaveUp { reason }) if !reason.is_empty() => Some(reason),
        Some(RootRun::GaveUp { .. } | RootRun::Going(_)) | None => None,
    }
}

fn parse(bytes: &[u8], user: &str, unit_started: SystemTime) -> Option<RootRun> {
    let file: StateFile = serde_json::from_slice(bytes).ok()?;
    if file.user.as_deref().is_some_and(|writer| writer != user) {
        return None;
    }
    if file.state != FAILED {
        return Some(RootRun::Going(RunState {
            state: file.state,
            detail: file.detail,
            stations: file.stations,
        }));
    }
    let gave_up_at = UNIX_EPOCH + Duration::try_from_secs_f64(file.since).ok()?;
    (gave_up_at >= unit_started).then_some(RootRun::GaveUp {
        reason: file.detail,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    #[test]
    fn a_run_that_gave_up_counts_only_when_it_gave_up_after_the_unit_started() {
        let failed = br#"{"state": "failed", "detail": "No Wi-Fi adapter", "user": "alice",
                          "since": 1000.5}"#;
        assert_eq!(
            parse(failed, "alice", at(1000)),
            Some(RootRun::GaveUp {
                reason: "No Wi-Fi adapter".to_owned()
            })
        );
        assert_eq!(parse(failed, "alice", at(1001)), None, "an earlier run's");
        let undated = br#"{"state": "failed", "detail": "No Wi-Fi adapter"}"#;
        assert_eq!(parse(undated, "alice", at(1000)), None);
        let negative = br#"{"state": "failed", "detail": "x", "since": -1}"#;
        assert_eq!(parse(negative, "alice", at(0)), None);
    }

    #[test]
    fn a_run_still_going_counts_whenever_it_wrote() {
        let going = br#"{"state": "error", "detail": "Can't share channel 6", "since": 5.0}"#;
        let Some(RootRun::Going(run)) = parse(going, "alice", at(1000)) else {
            panic!("a run still going");
        };
        assert_eq!(
            (run.state.as_str(), run.detail.as_str(), run.is_on()),
            ("error", "Can't share channel 6", false)
        );
        let on = parse(br#"{"state": "on", "stations": 2}"#, "alice", at(1000));
        assert!(matches!(on, Some(RootRun::Going(run)) if run.is_on() && run.stations == 2));
        assert_eq!(parse(b"{", "alice", at(0)), None);
    }

    #[test]
    fn another_users_run_reads_as_nothing() {
        let on = br#"{"state": "on", "user": "bob", "stations": 2}"#;
        assert_eq!(parse(on, "alice", at(0)), None);
        let failed = br#"{"state": "failed", "detail": "In use by alice's hotspot", "user": "bob",
                          "since": 1000.5}"#;
        assert_eq!(parse(failed, "alice", at(1000)), None);
    }

    #[test]
    fn only_the_helpers_give_up_statuses_count() {
        assert_eq!(GaveUpWith::from_exit_status(3), Some(GaveUpWith::Refused));
        assert_eq!(
            GaveUpWith::from_exit_status(4),
            Some(GaveUpWith::SetUpFailed)
        );
        for status in [0, 1, 2, 5, 143] {
            assert_eq!(GaveUpWith::from_exit_status(status), None, "{status}");
        }
    }
}
