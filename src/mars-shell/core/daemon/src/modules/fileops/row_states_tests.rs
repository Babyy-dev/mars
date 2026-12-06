use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::end_note;
use super::job::{JobId, JobKind, LandedAs, Phase, Problem, ProblemCode, Settled};
use super::job_row::Job;
use super::progress::Rate;
use super::summary;
use super::tests::request;
use crate::util::fingerprint::Fingerprint;

const STORED: [Phase; 9] = [
    Phase::Queued,
    Phase::Scanning,
    Phase::Running,
    Phase::Asking,
    Phase::Flushing,
    Phase::Done,
    Phase::Failed,
    Phase::Canceled,
    Phase::Interrupted,
];

const KINDS: [JobKind; 4] = [
    JobKind::Copy,
    JobKind::Restore,
    JobKind::ArchiveEdit,
    JobKind::Permissions,
];

const SHAPES: [&str; 9] = [
    "plain",
    "moving",
    "paused",
    "stalled",
    "waiting",
    "troubled",
    "left_in_both",
    "sweeping",
    "landed",
];

const ROWS_PIN: u64 = 7_888_724_208_070_453_209;

fn shaped(kind: JobKind, phase: Phase, shape: &str, began: Instant, now: Instant) -> Job {
    let source = Path::new("/home/me/a.jpg");
    let mut job = Job::new(
        JobId(7),
        request(
            kind,
            &[source, Path::new("/home/me/b")],
            Some(Path::new("/media/usb")),
        ),
        None,
        1.0,
    );
    job.phase = phase;
    job.clashes = 2;
    job.clash_msg = "2 clash".into();
    job.ended = phase.is_over().then_some(2.0);
    match shape {
        "paused" => job.paused = true,
        "moving" => job.rate = Some(Rate::starting(now, 0)),
        "stalled" => job.rate = Some(Rate::starting(began, 0)),
        "waiting" => job.waits_for = Some(JobId(3)),
        "troubled" => job.problems.push(Problem {
            path: source.to_path_buf(),
            code: ProblemCode::Denied,
            msg: "denied".into(),
        }),
        "left_in_both" => job.left_in_both.push(PathBuf::from("/home/me/b")),
        "sweeping" => job.unswept.push(PathBuf::from("/media/usb/.part")),
        "landed" => {
            job.problems.push(Problem {
                path: source.to_path_buf(),
                code: ProblemCode::Failed,
                msg: "failed".into(),
            });
            job.settled.insert(
                source.to_path_buf(),
                Settled {
                    source: source.to_path_buf(),
                    troubled: true,
                    landed: Some(LandedAs {
                        path: PathBuf::from("/media/usb/a.jpg"),
                        print: Fingerprint::read(Path::new("/")).expect("root"),
                    }),
                },
            );
        }
        _ => {}
    }
    job
}

fn rendered(job: &Job, now: Instant) -> Value {
    let active: Vec<_> = job.active(now).into_iter().collect();
    json!({
        "row": job.row(now, Some("u1"), Some(("f1", 2))),
        "summary": summary::summary(&active, usize::from(job.waits_for_the_user())),
        "note": end_note::note_of(job),
        "why": job.why_it_waits(),
        "can_retry": job.can_retry(),
        "can_continue": job.can_continue(),
    })
}

fn every_row() -> String {
    let began = Instant::now();
    let now = began + Duration::from_secs(20);
    let mut lines = Vec::new();
    for kind in KINDS {
        for phase in STORED {
            for shape in SHAPES {
                let job = shaped(kind, phase, shape, began, now);
                lines.push(format!("{kind} {phase} {shape} {}\n", rendered(&job, now)));
            }
        }
    }
    lines.concat()
}

fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[test]
fn every_stored_phase_and_shape_renders_the_rows_it_always_did() {
    let rows = every_row();
    assert_eq!(fnv(&rows), ROWS_PIN, "{rows}");
}
