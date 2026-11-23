use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use rustix::fs::{AtFlags, CWD, Stat, StatxFlags};
use rustix::io::Errno;
use tokio::time::Instant;

use super::super::files::trash::Trashed;
use super::super::props::permissions::Before;
use super::job::{JobId, JobKind};
use super::walking::{self, Identity};
use crate::util::random_hex;

pub(super) const UNDO_LASTS: Duration = Duration::from_mins(10);
const MOST_TOKENS: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct Fingerprint {
    pub identity: Identity,
    born: Option<(i64, u32)>,
    size: u64,
    modified: (i64, u64),
    changed: (i64, u64),
}

impl Fingerprint {
    fn of(stat: &Stat) -> Fingerprint {
        Fingerprint {
            identity: Identity::of(stat),
            born: None,
            size: walking::size_of(stat),
            modified: (stat.st_mtime, stat.st_mtime_nsec),
            changed: (stat.st_ctime, stat.st_ctime_nsec),
        }
    }

    pub(super) fn read(path: &Path) -> Result<Fingerprint, Errno> {
        let stat = rustix::fs::lstat(path)?;
        Ok(Fingerprint {
            born: born(path),
            ..Fingerprint::of(&stat)
        })
    }

    #[must_use]
    pub(super) fn same_item(&self, other: &Fingerprint) -> bool {
        self.identity == other.identity && self.born == other.born
    }
}

fn born(path: &Path) -> Option<(i64, u32)> {
    let found = rustix::fs::statx(CWD, path, AtFlags::SYMLINK_NOFOLLOW, StatxFlags::BTIME).ok()?;
    let known = StatxFlags::from_bits_retain(found.stx_mask).contains(StatxFlags::BTIME);
    known.then_some((found.stx_btime.tv_sec, found.stx_btime.tv_nsec))
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) enum Undoable {
    Placed {
        now_at: PathBuf,
        came_from: PathBuf,
        print: Fingerprint,
    },
    Trashed(Trashed),
    Mode {
        path: PathBuf,
        identity: Identity,
        before: Before,
    },
    Made {
        path: PathBuf,
        print: Fingerprint,
        folder: bool,
    },
    Forever {
        path: PathBuf,
        print: Fingerprint,
    },
}

impl Undoable {
    #[must_use]
    pub(super) fn shown_path(&self) -> &Path {
        match self {
            Undoable::Placed { now_at, .. } => now_at,
            Undoable::Trashed(trashed) => &trashed.original,
            Undoable::Mode { path, .. }
            | Undoable::Made { path, .. }
            | Undoable::Forever { path, .. } => path,
        }
    }

    #[must_use]
    pub(super) fn returns_to(&self) -> &Path {
        match self {
            Undoable::Placed { came_from, .. } => came_from,
            Undoable::Trashed(trashed) => &trashed.original,
            Undoable::Mode { path, .. }
            | Undoable::Made { path, .. }
            | Undoable::Forever { path, .. } => path,
        }
    }
}

#[derive(Debug)]
pub(super) struct UndoPlan {
    pub undoes: Option<JobKind>,
    pub items: Vec<Undoable>,
}

struct Token {
    text: String,
    job: Option<JobId>,
    window: Option<String>,
    until: Instant,
    plan: Arc<UndoPlan>,
}

#[derive(Default)]
pub(super) struct UndoBook {
    tokens: Vec<Token>,
}

impl UndoBook {
    pub(super) fn keep(
        &mut self,
        job: JobId,
        window: Option<String>,
        plan: UndoPlan,
        now: Instant,
    ) {
        if plan.undoes == Some(JobKind::Delete) {
            return;
        }
        self.keep_for(Some(job), window, plan, now);
    }

    pub(super) fn keep_standalone(
        &mut self,
        window: Option<String>,
        plan: UndoPlan,
        now: Instant,
    ) -> Option<String> {
        self.keep_for(None, window, plan, now)
    }

    fn keep_for(
        &mut self,
        job: Option<JobId>,
        window: Option<String>,
        plan: UndoPlan,
        now: Instant,
    ) -> Option<String> {
        if plan.items.is_empty() {
            return None;
        }
        let text = random_hex();
        self.tokens.push(Token {
            text: text.clone(),
            job,
            window,
            until: now + UNDO_LASTS,
            plan: Arc::new(plan),
        });
        if self.tokens.len() > MOST_TOKENS {
            self.tokens.remove(0);
        }
        Some(text)
    }

    #[must_use]
    pub(super) fn token_of(&self, job: JobId, now: Instant) -> Option<&str> {
        self.tokens
            .iter()
            .find(|token| token.job == Some(job) && token.until > now)
            .map(|token| token.text.as_str())
    }

    pub(super) fn take(&mut self, text: &str, now: Instant) -> Option<Arc<UndoPlan>> {
        self.forget_expired(now);
        let at = self.tokens.iter().position(|token| token.text == text)?;
        Some(self.tokens.remove(at).plan)
    }

    pub(super) fn latest_of(&self, window: &str, now: Instant) -> Option<&str> {
        self.tokens
            .iter()
            .rev()
            .find(|token| token.until > now && token.window.as_deref() == Some(window))
            .map(|token| token.text.as_str())
    }

    pub(super) fn forget_expired(&mut self, now: Instant) {
        self.tokens.retain(|token| token.until > now);
    }

    #[must_use]
    pub(super) fn next_expiry(&self) -> Option<Instant> {
        self.tokens.iter().map(|token| token.until).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(items: usize) -> UndoPlan {
        let item = Undoable::Placed {
            now_at: PathBuf::from("/b/a"),
            came_from: PathBuf::from("/a/a"),
            print: Fingerprint::read(Path::new("/")).unwrap(),
        };
        UndoPlan {
            undoes: Some(JobKind::Move),
            items: vec![item; items],
        }
    }

    #[test]
    fn tokens_last_ten_minutes_are_used_once_and_keep_the_newest_twenty() {
        let now = Instant::now();
        let mut book = UndoBook::default();
        book.keep(JobId(1), None, plan(0), now);
        assert_eq!(book.token_of(JobId(1), now), None);
        for id in 1..=21 {
            book.keep(JobId(id), None, plan(1), now);
        }
        assert_eq!(book.token_of(JobId(1), now), None);
        let token = book.token_of(JobId(2), now).unwrap().to_string();
        assert!(book.token_of(JobId(2), now + UNDO_LASTS).is_none());
        assert!(book.take(&token, now).is_some());
        assert!(book.take(&token, now).is_none());
        let late = book.token_of(JobId(3), now).unwrap().to_string();
        assert!(book.take(&late, now + UNDO_LASTS).is_none());
    }

    #[test]
    fn the_latest_token_of_a_window_is_found_and_standalone_ones_count() {
        let now = Instant::now();
        let mut book = UndoBook::default();
        book.keep(JobId(1), Some("w1".into()), plan(1), now);
        let made = book
            .keep_standalone(Some("w1".into()), plan(1), now)
            .unwrap();
        book.keep(JobId(2), Some("w2".into()), plan(1), now);
        assert_eq!(book.latest_of("w1", now), Some(made.as_str()));
        assert_eq!(book.latest_of("w3", now), None);
        assert_eq!(book.latest_of("w1", now + UNDO_LASTS), None);
        assert!(book.keep_standalone(None, plan(0), now).is_none());
    }
}
