use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use tokio::task::JoinSet;

use super::Done;
use super::mime::MimeDb;
use super::pages::{self, MOST_KEPT_BYTES, PageAsk, Renders};
use crate::mailbox::Reply;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let root =
            std::env::temp_dir().join(format!("mars-core-pages-{}-{name}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(&root).unwrap();
        Scratch(root)
    }

    fn page(&self, name: &str, bytes: u64, age: Duration) -> PathBuf {
        let path = self.0.join(name);
        let file = fs::File::create(&path).unwrap();
        file.set_len(bytes).unwrap();
        let then = SystemTime::now() - age;
        file.set_times(fs::FileTimes::new().set_accessed(then).set_modified(then))
            .unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

const MINUTE: Duration = Duration::from_mins(1);
const DAY: Duration = Duration::from_hours(24);

#[test]
fn old_pages_and_abandoned_parts_go_and_the_cache_keeps_its_newest_bytes() {
    let scratch = Scratch::new("prune");
    let half = MOST_KEPT_BYTES / 2 + 1;
    let newest = scratch.page("newest.png", half, MINUTE);
    let second = scratch.page("second.png", half, 2 * MINUTE);
    let too_much = scratch.page("too-much.png", 1, 3 * MINUTE);
    let stale = scratch.page("stale.png", 1, 31 * DAY);
    let writing = scratch.page("writing.part.png", 1, MINUTE);
    let abandoned = scratch.page("abandoned.part.png", 1, DAY);
    pages::forget_pages(&scratch.0, SystemTime::now());
    let here = |path: &Path| path.exists();
    assert!(here(&newest));
    assert!(!here(&second));
    assert!(!here(&too_much));
    assert!(!here(&stale));
    assert!(here(&writing));
    assert!(!here(&abandoned));
}

#[test]
fn a_picture_used_again_outlives_the_prune_that_follows() {
    let scratch = Scratch::new("reuse");
    let pdf_changed = SystemTime::now() - 41 * DAY;
    let picture = scratch.page("old.png", 1, 40 * DAY);
    assert!(pages::reusable(&picture, pdf_changed));
    pages::forget_pages(&scratch.0, SystemTime::now());
    assert!(picture.exists());
}

#[test]
fn a_pdf_replaced_by_an_older_dated_version_after_a_reuse_is_rendered_again() {
    let scratch = Scratch::new("reuse-then-replaced");
    let picture = scratch.page("report.png", 1, 10 * DAY);
    assert!(pages::reusable(&picture, SystemTime::now() - 20 * DAY));
    let replaced_keeping_its_date = SystemTime::now() - 5 * DAY;
    assert!(!pages::reusable(&picture, replaced_keeping_its_date));
}

#[test]
fn a_picture_used_after_the_prune_looked_at_it_stays() {
    let scratch = Scratch::new("used-meanwhile");
    let picture = scratch.page("old.png", 1, 40 * DAY);
    assert!(pages::reusable(&picture, SystemTime::now() - 41 * DAY));
    let prune_judging_later = SystemTime::now() + 31 * DAY;
    pages::forget_pages(&scratch.0, prune_judging_later);
    assert!(picture.exists());
}

fn ask(client: u64, pdf: &str, reply: Reply) -> PageAsk {
    PageAsk {
        client,
        pdf: pdf.into(),
        reply,
    }
}

#[tokio::test]
async fn a_newer_page_from_the_same_caller_cancels_the_earlier_one() {
    let mime = Arc::new(MimeDb::from_folders(vec![PathBuf::from("/usr/share/mime")]));
    let mut renders = Renders::default();
    let mut jobs = JoinSet::new();
    let (first, first_answer) = Reply::local();
    let (second, second_answer) = Reply::local();
    let (other, other_answer) = Reply::local();
    renders.start(ask(1, "/a.txt", first), Arc::clone(&mime), &mut jobs);
    renders.start(ask(1, "/b.txt", second), Arc::clone(&mime), &mut jobs);
    renders.start(ask(2, "/c.txt", other), mime, &mut jobs);
    while let Some(done) = jobs.join_next().await {
        if let Ok(Done::Paged {
            client,
            asked,
            result,
        }) = done
        {
            renders.finished(client, asked, result);
        }
    }
    assert_eq!(first_answer.await.unwrap().unwrap_err().code, "canceled");
    assert_eq!(
        second_answer.await.unwrap().unwrap_err().code,
        "bad_request"
    );
    assert_eq!(other_answer.await.unwrap().unwrap_err().code, "bad_request");
}
