use std::env;
use std::path::PathBuf;

use tokio::sync::mpsc;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::mpsc::UnboundedSender;

use super::home;
use super::pages;
use super::places::Page;
use super::places::Places;
use super::places::PlacesError;
use super::places::Snapshot;
use super::text::lower;
use super::text::split;
use super::xdg_dir;
use crate::module::Ctx;
use crate::options::Profile;
use crate::util::send_if_listening;

const TEST_ZEN_HOME: &str = "MARS_CORE_ZEN_HOME";

struct PageQuery {
    generation: i64,
    words: Vec<String>,
}

pub(super) struct PageAnswer {
    generation: i64,
    places: Option<Places>,
    found: Result<Vec<Page>, PlacesError>,
}

pub(super) struct PageSearch {
    snapshot: Option<Snapshot>,
    places: Option<Places>,
    asked: Option<i64>,
    waiting: Option<PageQuery>,
    found: Vec<Page>,
    answers_sender: UnboundedSender<PageAnswer>,
    pub answers: UnboundedReceiver<PageAnswer>,
}

#[must_use]
pub(super) fn zen_homes(profile: Profile) -> Vec<PathBuf> {
    match profile {
        Profile::Test => env::var_os(TEST_ZEN_HOME)
            .filter(|home| !home.is_empty())
            .map(PathBuf::from)
            .into_iter()
            .collect(),
        Profile::Live | Profile::Dev => vec![
            xdg_dir("XDG_CONFIG_HOME", ".config").join("zen"),
            home().join(".zen"),
        ],
    }
}

#[must_use]
pub(super) fn copies_folder() -> PathBuf {
    xdg_dir("XDG_CACHE_HOME", ".cache").join("mars/launcher/zen")
}

impl PageSearch {
    #[must_use]
    pub(super) fn new(snapshot: Option<Snapshot>) -> PageSearch {
        let (answers_sender, answers) = mpsc::unbounded_channel();
        PageSearch {
            snapshot,
            places: None,
            asked: None,
            waiting: None,
            found: Vec::new(),
            answers_sender,
            answers,
        }
    }

    pub(super) fn reopen(&mut self, snapshot: Option<Snapshot>) {
        self.snapshot = snapshot;
        self.close();
    }

    pub(super) fn close(&mut self) {
        self.places = None;
        self.waiting = None;
        self.found.clear();
    }

    #[must_use]
    pub(super) fn found(&self) -> &[Page] {
        &self.found
    }

    #[must_use]
    pub(super) fn expects(&self, generation: i64) -> bool {
        self.asked == Some(generation)
            || self
                .waiting
                .as_ref()
                .is_some_and(|query| query.generation == generation)
    }

    pub(super) fn ask(&mut self, ctx: &Ctx, generation: i64, text: &str) {
        let words: Vec<String> = split(&lower(text)).into_iter().map(String::from).collect();
        if self.snapshot.is_none() || !pages::wanted(text, &words) {
            self.waiting = None;
            return;
        }
        let query = PageQuery { generation, words };
        if self.asked.is_some() {
            self.waiting = Some(query);
        } else {
            self.start(ctx, query);
        }
    }

    pub(super) fn arrived(
        &mut self,
        ctx: &Ctx,
        answer: PageAnswer,
        generation: i64,
        shown: bool,
    ) -> bool {
        self.asked = None;
        if shown {
            self.places = answer.places;
        }
        let current = answer.generation == generation;
        match answer.found {
            Ok(found) if current => self.found = found,
            Ok(_) => {}
            Err(error) => {
                log::info!("launcher: no pages from Zen until it opens again: {error}");
                self.snapshot = None;
                self.places = None;
                self.waiting = None;
            }
        }
        if let Some(query) = self.waiting.take()
            && query.generation == generation
        {
            self.start(ctx, query);
        }
        current
    }

    fn start(&mut self, ctx: &Ctx, query: PageQuery) {
        let Some(snapshot) = self.snapshot.clone() else {
            return;
        };
        self.asked = Some(query.generation);
        let places = self.places.take();
        let answers = self.answers_sender.clone();
        ctx.spawn(async move {
            let answer = tokio::task::spawn_blocking(move || search(&snapshot, places, &query))
                .await
                .expect("searching the copy of Zen's history doesn't panic");
            send_if_listening(&answers, answer);
        });
    }
}

fn search(snapshot: &Snapshot, places: Option<Places>, query: &PageQuery) -> PageAnswer {
    let generation = query.generation;
    match places.map_or_else(|| snapshot.open(), Ok) {
        Ok(places) => {
            let found = places.find(&query.words);
            PageAnswer {
                generation,
                places: Some(places),
                found,
            }
        }
        Err(error) => PageAnswer {
            generation,
            places: None,
            found: Err(error),
        },
    }
}
