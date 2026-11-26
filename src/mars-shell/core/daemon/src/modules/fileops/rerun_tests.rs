use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::end_note;
use super::job::{JobId, JobKind, LandedAs, Phase, Problem, ProblemCode, Settled};
use super::job_row::Job;
use super::tests::request;
use crate::util::fingerprint::Fingerprint;

fn job(kind: JobKind, phase: Phase, sources: &[&Path], codes: &[ProblemCode]) -> Job {
    let mut job = Job::new(
        JobId(4),
        request(kind, sources, Some(Path::new("/home/me"))),
        None,
        0.0,
    );
    job.phase = phase;
    job.problems = codes
        .iter()
        .map(|code| Problem {
            path: PathBuf::from("/home/me/a.txt"),
            code: *code,
            msg: String::new(),
        })
        .collect();
    job
}

fn settle(job: &mut Job, source: &Path, troubled: bool, landed: Option<&Path>) {
    let landed = landed.map(|path| LandedAs {
        path: path.to_path_buf(),
        print: Fingerprint::read(Path::new("/")).unwrap(),
    });
    let source = source.to_path_buf();
    let settled = Settled {
        source: source.clone(),
        troubled,
        landed,
    };
    job.settled.insert(source, settled);
}

fn actions_of(job: &Job) -> Value {
    job.row(std::time::Instant::now(), None, None)["actions"].clone()
}

#[test]
fn a_row_whose_problems_only_inform_offers_no_try_again() {
    let a = Path::new("/home/me/a.txt");
    let informed = job(
        JobKind::Copy,
        Phase::Done,
        &[a],
        &[
            ProblemCode::KeptBoth,
            ProblemCode::Metadata,
            ProblemCode::ReplacedForGood,
        ],
    );
    assert_eq!(actions_of(&informed), json!(["dismiss"]));
    assert!(!informed.can_retry());
    let failed = job(
        JobKind::Copy,
        Phase::Done,
        &[a],
        &[ProblemCode::Metadata, ProblemCode::Denied],
    );
    assert_eq!(actions_of(&failed), json!(["retry", "dismiss"]));
}

#[test]
fn a_cut_off_row_offers_no_discard_while_its_pieces_are_still_removed() {
    let a = Path::new("/home/me/a.txt");
    let mut cut = job(
        JobKind::Copy,
        Phase::Interrupted,
        &[a],
        &[ProblemCode::CutOff],
    );
    cut.unswept = vec![PathBuf::from("/run/user/1000/gvfs/share")];
    assert_eq!(actions_of(&cut), json!([]));
    assert!(!cut.can_continue());
    assert!(
        end_note::outcome(&cut)
            .iter()
            .any(|line| line.contains("still being removed"))
    );
    cut.unswept.clear();
    assert_eq!(actions_of(&cut), json!(["continue", "discard"]));
}

#[test]
fn a_rerun_takes_only_unfinished_sources_and_finishes_partly_landed_roots_in_place() {
    let (a, b, c) = (
        Path::new("/home/me/a"),
        Path::new("/home/me/b"),
        Path::new("/home/me/c"),
    );
    let mut ended = job(
        JobKind::Duplicate,
        Phase::Done,
        &[a, b, c],
        &[ProblemCode::Denied],
    );
    settle(&mut ended, a, false, Some(Path::new("/home/me/a 2")));
    settle(&mut ended, b, true, Some(Path::new("/home/me/b 2")));

    let rerun = ended.rerun();

    assert_eq!(rerun.sources, [b, c]);
    assert!(rerun.retrying);
    assert_eq!(
        rerun.landed_as(b).map(|landed| landed.path.clone()),
        Some(PathBuf::from("/home/me/b 2"))
    );
    assert!(rerun.landed_as(a).is_none());
    let mut again = job(
        JobKind::Duplicate,
        Phase::Done,
        &[b, c],
        &[ProblemCode::Denied],
    );
    again.request.partly_landed = rerun.partly_landed;
    settle(&mut again, c, false, Some(Path::new("/home/me/c 2")));
    assert_eq!(again.rerun().sources, [b]);
    assert!(again.rerun().landed_as(b).is_some());
}

#[test]
fn nothing_is_offered_once_every_source_finished_or_its_archive_was_rewritten() {
    let a = Path::new("/home/me/a");
    let mut finished = job(JobKind::Duplicate, Phase::Interrupted, &[a], &[]);
    settle(&mut finished, a, false, None);
    assert_eq!(actions_of(&finished), json!(["discard"]));
    let archive = Path::new("/home/me/pack.zip");
    let mut rewritten = job(
        JobKind::ArchiveEdit,
        Phase::Done,
        &[a],
        &[ProblemCode::Denied],
    );
    settle(&mut rewritten, archive, false, Some(archive));
    assert_eq!(actions_of(&rewritten), json!(["dismiss"]));
    assert!(
        end_note::outcome(&rewritten)
            .iter()
            .any(|line| line.contains("already rewritten"))
    );
}
