use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use tokio::fs;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::acts;
use super::codes::{self, Code};
use super::finds::Find;
use super::language;
use super::ocr::{self, Word};
use super::picture::Picture;
use super::screen_translation::{self, LaidOver};
use super::sections::SectionFinder;
use super::selection::{self, Selection};
use super::shot::Shot;
use super::translate::{self, TranslateError};
use super::word_moves;
use crate::module::Ctx;

pub(super) const TOPIC: &str = "lens";
pub(super) const WORDS_TOPIC: &str = "lens.words";
pub(super) const CODES_TOPIC: &str = "lens.codes";
pub(super) const OVERLAY_TOPIC: &str = "lens.overlay";

pub(super) enum Screen {
    Reading,
    Read {
        words: Arc<[Word]>,
        moves: Vec<Value>,
    },
    Failed(String),
}

pub(super) struct ScreenWords {
    words: Vec<Word>,
    moves: Vec<Value>,
}

pub(super) enum Overlay {
    Off,
    Waiting(String),
    Working,
    Shown(Vec<Value>),
}

pub(super) enum Step {
    ScreenRead {
        generation: u64,
        read: Result<ScreenWords, String>,
    },
    CodesFound {
        generation: u64,
        codes: Vec<Code>,
    },
    FinderBuilt {
        generation: u64,
        finder: Arc<SectionFinder>,
    },
    ThumbReady {
        generation: u64,
        id: u64,
    },
    AreaRead {
        generation: u64,
        id: u64,
        words: Result<Vec<Word>, String>,
    },
    AreaCodes {
        generation: u64,
        id: u64,
        codes: Vec<String>,
    },
    Translated {
        generation: u64,
        id: u64,
        answer: Value,
    },
    ScreenTranslated {
        generation: u64,
        request: u64,
        language: String,
        laid: Result<LaidOver, TranslateError>,
    },
}

impl Step {
    fn generation(&self) -> u64 {
        match self {
            Step::ScreenRead { generation, .. }
            | Step::CodesFound { generation, .. }
            | Step::FinderBuilt { generation, .. }
            | Step::ThumbReady { generation, .. }
            | Step::AreaRead { generation, .. }
            | Step::AreaCodes { generation, .. }
            | Step::Translated { generation, .. }
            | Step::ScreenTranslated { generation, .. } => *generation,
        }
    }
}

pub(super) struct Opened {
    pub generation: u64,
    pub shot: Arc<Shot>,
    pub screen: Screen,
    pub codes: Vec<Code>,
    pub selection: Option<Selection>,
    pub translation: Option<Value>,
    pub overlay: Overlay,
    pub overlay_request: u64,
    pub finder: Option<Arc<SectionFinder>>,
    pub tasks: Vec<JoinHandle<()>>,
    pub next_selection: u64,
}

impl Opened {
    pub(super) fn keep(&mut self, task: JoinHandle<()>) {
        self.tasks.retain(|running| !running.is_finished());
        self.tasks.push(task);
    }

    fn chosen(&mut self, id: u64) -> Option<&mut Selection> {
        self.selection.as_mut().filter(|s| s.id == id)
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

pub(super) struct Lens {
    pub ctx: Ctx,
    pub dir: PathBuf,
    pub generation: u64,
    pub opened: Option<Opened>,
    pub language: String,
    pub steps: mpsc::UnboundedSender<Step>,
}

#[must_use]
pub(super) fn language_name(code: &str) -> &str {
    translate::LANGUAGES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or(code, |(_, name)| name)
}

async fn screen_words(shot: Arc<Shot>) -> Result<ScreenWords, String> {
    let scale = shot.scale();
    let found = ocr::read(Arc::clone(&shot.picture))
        .await
        .map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(move || {
        let words: Vec<Word> = found.iter().map(|w| w.scaled_down(scale)).collect();
        let moves = word_moves::screen_words(&words);
        ScreenWords { words, moves }
    })
    .await
    .map_err(|e| e.to_string())
}

async fn screen_codes(shot: Arc<Shot>) -> Vec<Code> {
    let scale = shot.scale();
    let mut codes = codes::scan(&shot.path).await;
    for code in &mut codes {
        code.bounds.left /= scale;
        code.bounds.top /= scale;
        code.bounds.right /= scale;
        code.bounds.bottom /= scale;
    }
    codes
}

async fn section_finder(shot: Arc<Shot>) -> Option<Arc<SectionFinder>> {
    tokio::task::spawn_blocking(move || {
        Arc::new(SectionFinder::new(&shot.picture, shot.width, shot.height))
    })
    .await
    .ok()
}

impl Lens {
    pub(super) async fn run(ctx: Ctx) -> anyhow::Result<()> {
        let (steps, mut steps_rx) = mpsc::unbounded_channel();
        let dir = ctx.opts.dir.join("lens");
        fs::remove_dir_all(acts::upload_folder()).await.ok();
        let mut lens = Lens {
            ctx,
            dir,
            generation: 0,
            opened: None,
            language: language::saved().await,
            steps,
        };
        lens.publish_all();
        loop {
            tokio::select! {
                Some(step) = steps_rx.recv() => lens.take_step(step),
                cmd = lens.ctx.cmd() => lens.command(cmd).await,
            }
        }
    }

    pub(super) fn start_screen_reading(&mut self) {
        let Some(opened) = &mut self.opened else {
            return;
        };
        let generation = opened.generation;
        let (shot, steps) = (Arc::clone(&opened.shot), self.steps.clone());
        opened.keep(self.ctx.spawn(async move {
            let read = screen_words(shot).await;
            steps.send(Step::ScreenRead { generation, read }).ok();
        }));
        let (shot, steps) = (Arc::clone(&opened.shot), self.steps.clone());
        opened.keep(self.ctx.spawn(async move {
            let codes = screen_codes(shot).await;
            steps.send(Step::CodesFound { generation, codes }).ok();
        }));
        let (shot, steps) = (Arc::clone(&opened.shot), self.steps.clone());
        opened.keep(self.ctx.spawn(async move {
            if let Some(finder) = section_finder(shot).await {
                steps.send(Step::FinderBuilt { generation, finder }).ok();
            }
        }));
    }

    pub(super) fn start_area_reading(&mut self, id: u64, picture: &Arc<Picture>, thumb: PathBuf) {
        self.start_thumbnail(id, picture, thumb);
        let Some(opened) = &mut self.opened else {
            return;
        };
        let generation = opened.generation;
        let (scanned, steps) = (Arc::clone(picture), self.steps.clone());
        let scan_file = self.dir.join(format!("area-{id}.ppm"));
        opened.keep(self.ctx.spawn(async move {
            let codes = area_codes(&scanned, &scan_file).await;
            steps
                .send(Step::AreaCodes {
                    generation,
                    id,
                    codes,
                })
                .ok();
        }));
        let (read, steps) = (Arc::clone(picture), self.steps.clone());
        opened.keep(self.ctx.spawn(async move {
            let words = ocr::read(read).await.map_err(|e| e.to_string());
            steps
                .send(Step::AreaRead {
                    generation,
                    id,
                    words,
                })
                .ok();
        }));
    }

    pub(super) fn start_thumbnail(&mut self, id: u64, picture: &Arc<Picture>, thumb: PathBuf) {
        let Some(opened) = &mut self.opened else {
            return;
        };
        let generation = opened.generation;
        let (small, steps) = (Arc::clone(picture), self.steps.clone());
        opened.keep(self.ctx.spawn(async move {
            if write_thumbnail(small, &thumb).await {
                steps.send(Step::ThumbReady { generation, id }).ok();
            }
        }));
    }

    pub(super) fn start_screen_translation(&mut self, language: String) {
        let Some(opened) = &mut self.opened else {
            return;
        };
        opened.overlay_request += 1;
        let words = match &opened.screen {
            Screen::Reading => {
                opened.overlay = Overlay::Waiting(language);
                return;
            }
            Screen::Read { words, .. } => Arc::clone(words),
            Screen::Failed(error) => {
                let note = format!("Couldn't read the screen's text: {error}");
                opened.overlay = Overlay::Off;
                self.ctx.event(TOPIC, "lens.note", json!({ "text": note }));
                return;
            }
        };
        opened.overlay = Overlay::Working;
        let (shot, steps) = (Arc::clone(&opened.shot), self.steps.clone());
        let (generation, request) = (opened.generation, opened.overlay_request);
        opened.keep(self.ctx.spawn(async move {
            let laid = screen_translation::translated_screen(shot, words, language.clone()).await;
            let step = Step::ScreenTranslated {
                generation,
                request,
                language,
                laid,
            };
            steps.send(step).ok();
        }));
    }

    fn take_step(&mut self, step: Step) {
        let Some(opened) = &mut self.opened else {
            return;
        };
        if step.generation() != opened.generation {
            return;
        }
        match step {
            Step::ScreenRead { read, .. } => self.screen_read(read),
            Step::CodesFound { codes, .. } => {
                opened.codes = codes;
                self.publish_codes();
            }
            Step::FinderBuilt { finder, .. } => {
                opened.finder.get_or_insert(finder);
            }
            Step::ThumbReady { id, .. } => {
                if let Some(chosen) = opened.chosen(id) {
                    chosen.thumb_ready = true;
                    self.publish();
                }
            }
            Step::AreaRead { id, words, .. } => {
                if let Some(chosen) = opened.chosen(id) {
                    chosen.read(words);
                    self.publish();
                }
            }
            Step::AreaCodes { id, codes, .. } => {
                if let Some(chosen) = opened.chosen(id) {
                    chosen.add_codes(codes);
                    self.publish();
                }
            }
            Step::Translated { id, answer, .. } => {
                if opened.chosen(id).is_some() {
                    opened.translation = Some(answer);
                    self.publish();
                }
            }
            Step::ScreenTranslated {
                request,
                language,
                laid,
                ..
            } => {
                if request == opened.overlay_request {
                    self.show_screen_translation(&language, laid);
                    self.publish_overlay();
                }
            }
        }
    }

    fn screen_read(&mut self, read: Result<ScreenWords, String>) {
        let Some(opened) = &mut self.opened else {
            return;
        };
        opened.screen = match read {
            Ok(read) => Screen::Read {
                words: Arc::from(read.words),
                moves: read.moves,
            },
            Err(error) => Screen::Failed(error),
        };
        if let Overlay::Waiting(language) = &opened.overlay {
            let language = language.clone();
            self.start_screen_translation(language);
            self.publish_overlay();
        }
        self.publish_words();
    }

    fn show_screen_translation(&mut self, language: &str, laid: Result<LaidOver, TranslateError>) {
        let Some(opened) = &mut self.opened else {
            return;
        };
        let note = match laid {
            Ok(laid) if !laid.items.is_empty() => {
                opened.overlay = Overlay::Shown(laid.items);
                let Some(failure) = laid.failure else {
                    return;
                };
                format!("Some paragraphs weren't translated: {failure}")
            }
            Ok(_) => {
                opened.overlay = Overlay::Off;
                format!(
                    "Nothing to translate: the text is already in {}. Pick another language with the {} button or ⇧T.",
                    language_name(language),
                    language.to_uppercase()
                )
            }
            Err(error) => {
                opened.overlay = Overlay::Off;
                format!("Translation failed: {error}")
            }
        };
        self.ctx.event(TOPIC, "lens.note", json!({ "text": note }));
    }

    pub(super) fn publish(&self) {
        let mut value = match &self.opened {
            None => json!({"open": false}),
            Some(opened) => opened_json(opened),
        };
        value["languages"] = json!(languages());
        value["language"] = json!(self.language);
        self.ctx.state(TOPIC, value);
    }

    fn publish_words(&self) {
        let words = match self.opened.as_ref().map(|o| &o.screen) {
            Some(Screen::Read { moves, .. }) => moves.clone(),
            _ => Vec::new(),
        };
        self.ctx.state(WORDS_TOPIC, json!({ "words": words }));
        self.publish();
    }

    fn publish_codes(&self) {
        let codes: Vec<Value> = self
            .opened
            .iter()
            .flat_map(|o| &o.codes)
            .map(code_json)
            .collect();
        self.ctx.state(CODES_TOPIC, json!({ "codes": codes }));
    }

    pub(super) fn publish_overlay(&self) {
        let (state, items) = match self.opened.as_ref().map(|o| &o.overlay) {
            None | Some(Overlay::Off) => ("off", Vec::new()),
            Some(Overlay::Waiting(_)) => ("waiting", Vec::new()),
            Some(Overlay::Working) => ("working", Vec::new()),
            Some(Overlay::Shown(items)) => ("shown", items.clone()),
        };
        self.ctx
            .state(OVERLAY_TOPIC, json!({"state": state, "items": items}));
    }

    pub(super) fn publish_all(&self) {
        self.publish_words();
        self.publish_codes();
        self.publish_overlay();
    }
}

async fn write_thumbnail(picture: Arc<Picture>, thumb: &Path) -> bool {
    let png = tokio::task::spawn_blocking(move || selection::thumbnail(&picture).to_png()).await;
    match png {
        Ok(Ok(png)) => fs::write(thumb, png).await.is_ok(),
        _ => false,
    }
}

async fn area_codes(picture: &Picture, scan_file: &Path) -> Vec<String> {
    if fs::write(scan_file, picture.to_ppm()).await.is_err() {
        return Vec::new();
    }
    let found = codes::scan(scan_file).await;
    fs::remove_file(scan_file).await.ok();
    codes::distinct_texts(found)
}

fn code_json(code: &Code) -> Value {
    let b = code.bounds;
    let mut found = Find::code(code.text.clone()).json();
    found["x"] = json!(b.left);
    found["y"] = json!(b.top);
    found["w"] = json!(b.right - b.left);
    found["h"] = json!(b.bottom - b.top);
    found
}

fn languages() -> Vec<Value> {
    translate::LANGUAGES
        .iter()
        .map(|(code, name)| json!({"code": code, "name": name}))
        .collect()
}

fn opened_json(opened: &Opened) -> Value {
    let (screen, screen_error) = match &opened.screen {
        Screen::Reading => ("reading", None),
        Screen::Read { .. } => ("ready", None),
        Screen::Failed(error) => ("failed", Some(error.as_str())),
    };
    json!({
        "open": true,
        "shot": opened.shot.json(),
        "screen": screen,
        "screenError": screen_error,
        "selection": opened.selection.as_ref().map(Selection::json),
        "translation": opened.translation,
    })
}
