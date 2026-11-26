use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use rustix::io::Errno;
use serde_json::{Value, json};

use super::super::props::request::Request as PermissionsRequest;
use super::archive_edits::Edit;
use super::trashed::TrashedItem;
use crate::util::fingerprint::Fingerprint;
use crate::util::wire_path::{self, wire_path};

const NOTHING_TO_RETRY: [&str; 3] = ["kept_both", "metadata", "replaced_for_good"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct JobId(pub u64);

impl fmt::Display for JobId {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}", self.0)
    }
}

impl FromStr for JobId {
    type Err = std::num::ParseIntError;

    fn from_str(text: &str) -> Result<JobId, Self::Err> {
        text.parse().map(JobId)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum JobKind {
    Copy,
    Move,
    Duplicate,
    Link,
    Trash,
    Delete,
    Undo,
    Restore,
    Purge,
    Empty,
    Permissions,
    Extract,
    ArchiveEdit,
}

impl JobKind {
    #[must_use]
    pub(super) fn reaches_into_trashes(self) -> bool {
        matches!(
            self,
            JobKind::Restore | JobKind::Purge | JobKind::Empty | JobKind::Undo
        )
    }

    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            JobKind::Copy => "copy",
            JobKind::Move => "move",
            JobKind::Duplicate => "duplicate",
            JobKind::Link => "link",
            JobKind::Trash => "trash",
            JobKind::Delete => "delete",
            JobKind::Undo => "undo",
            JobKind::Restore => "restore",
            JobKind::Purge => "purge",
            JobKind::Empty => "empty",
            JobKind::Permissions => "permissions",
            JobKind::Extract => "extract",
            JobKind::ArchiveEdit => "archive_edit",
        }
    }

    #[must_use]
    pub(super) fn parse_journaled(name: &str) -> Option<JobKind> {
        [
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
            JobKind::Extract,
            JobKind::ArchiveEdit,
        ]
        .into_iter()
        .find(|kind| kind.as_str() == name)
    }

    #[must_use]
    pub(super) fn continues_after_a_restart(self) -> bool {
        matches!(
            self,
            JobKind::Copy
                | JobKind::Move
                | JobKind::Duplicate
                | JobKind::Link
                | JobKind::Trash
                | JobKind::Delete
                | JobKind::Extract
        )
    }

    #[must_use]
    pub(super) fn works_in_a_trash(self) -> bool {
        matches!(self, JobKind::Restore | JobKind::Purge | JobKind::Empty)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    Queued,
    Scanning,
    Running,
    Paused,
    Asking,
    Stalled,
    Flushing,
    Done,
    Failed,
    Canceled,
    Interrupted,
}

impl Phase {
    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Phase::Queued => "queued",
            Phase::Scanning => "scanning",
            Phase::Running => "running",
            Phase::Paused => "paused",
            Phase::Asking => "asking",
            Phase::Stalled => "stalled",
            Phase::Flushing => "flushing",
            Phase::Done => "done",
            Phase::Failed => "failed",
            Phase::Canceled => "canceled",
            Phase::Interrupted => "interrupted",
        }
    }

    #[must_use]
    pub(super) fn is_over(self) -> bool {
        matches!(
            self,
            Phase::Done | Phase::Failed | Phase::Canceled | Phase::Interrupted
        )
    }

    #[must_use]
    pub(super) fn moves_bytes(self) -> bool {
        matches!(self, Phase::Running | Phase::Stalled)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ClashAnswer {
    Replace,
    KeepBoth,
    Skip,
}

impl FromStr for ClashAnswer {
    type Err = ();

    fn from_str(text: &str) -> Result<ClashAnswer, ()> {
        match text {
            "replace" => Ok(ClashAnswer::Replace),
            "keep_both" => Ok(ClashAnswer::KeepBoth),
            "skip" => Ok(ClashAnswer::Skip),
            _ => Err(()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Answer {
    All(ClashAnswer),
    Each(Vec<ClashAnswer>),
    Password(Option<String>),
}

#[derive(Clone, Debug)]
pub(super) struct Request {
    pub kind: JobKind,
    pub sources: Vec<PathBuf>,
    pub into: Option<PathBuf>,
    pub window: Option<String>,
    pub on_clash: Option<ClashAnswer>,
    pub retrying: bool,
    pub trashed: Vec<TrashedItem>,
    pub permissions: Option<PermissionsRequest>,
    pub edits: Vec<Edit>,
    pub partly_landed: Vec<Settled>,
}

impl Request {
    #[must_use]
    pub(super) fn landed_as(&self, source: &Path) -> Option<&LandedAs> {
        self.partly_landed
            .iter()
            .find(|settled| settled.source == source)
            .and_then(|settled| settled.landed.as_ref())
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Settled {
    #[serde(with = "wire_path::one")]
    pub source: PathBuf,
    pub troubled: bool,
    pub landed: Option<LandedAs>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct LandedAs {
    #[serde(with = "wire_path::one")]
    pub path: PathBuf,
    pub print: Fingerprint,
}

#[derive(Clone, Debug)]
pub(super) struct Problem {
    pub path: PathBuf,
    pub code: &'static str,
    pub msg: String,
}

impl Problem {
    #[must_use]
    pub(super) fn to_json(&self) -> Value {
        json!({"path": wire_path(&self.path), "code": self.code, "msg": self.msg})
    }

    #[must_use]
    pub(super) fn is_a_failure(&self) -> bool {
        !NOTHING_TO_RETRY.contains(&self.code)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Halt {
    Canceled,
    NoSpace,
    ReadOnly,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum ItemError {
    Halt(Halt),
    Problem { code: &'static str, error: Errno },
}

impl From<Halt> for ItemError {
    fn from(halt: Halt) -> ItemError {
        ItemError::Halt(halt)
    }
}

impl From<Errno> for ItemError {
    fn from(error: Errno) -> ItemError {
        match error {
            Errno::NOSPC | Errno::DQUOT => ItemError::Halt(Halt::NoSpace),
            Errno::ROFS => ItemError::Halt(Halt::ReadOnly),
            _ => ItemError::Problem {
                code: problem_code_of(error),
                error,
            },
        }
    }
}

#[must_use]
pub(super) fn problem_code_of(error: Errno) -> &'static str {
    match error {
        Errno::ACCESS | Errno::PERM => "denied",
        Errno::FBIG => "too_big",
        Errno::NOENT => "gone",
        _ => "failed",
    }
}

impl From<std::io::Error> for ItemError {
    fn from(error: std::io::Error) -> ItemError {
        ItemError::from(Errno::from_io_error(&error).unwrap_or(Errno::IO))
    }
}
