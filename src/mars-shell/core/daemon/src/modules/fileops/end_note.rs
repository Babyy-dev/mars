use serde_json::{Value, json};

use super::job::{JobId, JobKind, Phase, ProblemCode};
use super::job_row::Job;

pub(super) const ANSWERED: &str = "fileops.note_answered";
const SHOW: &str = "show";
const APP: &str = "Files";
const ICON: &str = "com.marslinux.files";
const CUT_OFF: &str = "cut off when the shell stopped";
const WHOLE_JOB_CUT_OFF: &str = "Cut off when the shell stopped";

#[must_use]
pub(super) fn key_of(id: JobId) -> String {
    format!("mars-fileops-{id}")
}

#[must_use]
pub(super) fn note_of(job: &Job) -> Option<Value> {
    if job.shown_by_its_picker() {
        return None;
    }
    let noun = noun(job.request.kind);
    let (summary, body) = match job.phase {
        Phase::Failed => (format!("{noun} failed"), failure(job)),
        Phase::Done if job.kept_until_dismissed() => (
            format!("{noun} finished with problems"),
            trouble(job).join("\n"),
        ),
        _ => return None,
    };
    Some(json!({
        "app": APP,
        "summary": summary,
        "body": body,
        "icon": ICON,
        "key": key_of(job.id),
        "actions": [[SHOW, "Show"]],
        "answer_to": ANSWERED,
    }))
}

#[must_use]
pub(super) fn outcome(job: &Job) -> Vec<String> {
    let mut lines = match job.phase {
        Phase::Failed => vec![failure(job)],
        Phase::Interrupted if job.problems.is_empty() => vec![WHOLE_JOB_CUT_OFF.into()],
        Phase::Done | Phase::Canceled | Phase::Interrupted => trouble(job),
        _ => return Vec::new(),
    };
    lines.extend(job.why_it_waits().map(str::to_string));
    lines
}

#[must_use]
pub(super) fn asks_to_show(args: &Value) -> bool {
    args.get("key").and_then(Value::as_str) == Some(SHOW)
}

fn failure(job: &Job) -> String {
    job.problems
        .last()
        .map(|problem| problem.msg.clone())
        .unwrap_or_default()
}

fn trouble(job: &Job) -> Vec<String> {
    let counted = |code: ProblemCode| {
        job.problems
            .iter()
            .filter(|problem| problem.code == code)
            .count()
    };
    let renamed = counted(ProblemCode::KeptBoth);
    let cut_off = counted(ProblemCode::CutOff);
    let stripped = counted(ProblemCode::Metadata);
    let replaced_for_good = counted(ProblemCode::ReplacedForGood);
    let missed = job.problems.len() - renamed - cut_off - stripped - replaced_for_good;
    let participle = participle(job.request.kind);
    [
        (missed, format!("couldn't be {participle}")),
        (renamed, "kept under a new name".into()),
        (cut_off, CUT_OFF.into()),
        (
            replaced_for_good,
            "replaced for good: no Trash there".into(),
        ),
        (stripped, "lost some details, such as dates".into()),
        (job.left_in_both.len(), "left in both places".into()),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, what)| format!("{} {what}", items(count)))
    .collect()
}

fn items(count: usize) -> String {
    match count {
        1 => "1 item".into(),
        count => format!("{count} items"),
    }
}

fn noun(kind: JobKind) -> &'static str {
    match kind {
        JobKind::Copy => "Copy",
        JobKind::Move => "Move",
        JobKind::Duplicate => "Duplicate",
        JobKind::Link => "Link",
        JobKind::Trash => "Move to Trash",
        JobKind::Delete | JobKind::Purge => "Delete",
        JobKind::Undo => "Undo",
        JobKind::Restore => "Put back",
        JobKind::Empty => "Empty Trash",
        JobKind::Permissions => "Permissions change",
        JobKind::Extract => "Extract",
        JobKind::ArchiveEdit => "Archive update",
        JobKind::Rename => "Rename",
        JobKind::Compress => "Compress",
    }
}

fn participle(kind: JobKind) -> &'static str {
    match kind {
        JobKind::Copy => "copied",
        JobKind::Move => "moved",
        JobKind::Duplicate => "duplicated",
        JobKind::Link => "linked",
        JobKind::Trash => "moved to the Trash",
        JobKind::Delete | JobKind::Purge | JobKind::Empty => "deleted",
        JobKind::Undo | JobKind::Restore => "put back",
        JobKind::Permissions => "changed",
        JobKind::Extract => "extracted",
        JobKind::ArchiveEdit => "updated",
        JobKind::Rename => "renamed",
        JobKind::Compress => "compressed",
    }
}
