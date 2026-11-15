use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::codes::{self, Code};
use super::ocr::{self, Word};
use super::screen_translation;
use super::sections::SectionFinder;
use super::selection::{self, Selection};
use super::shot::Shot;
use super::translate::{self, TranslateError};
use super::word_moves;
use crate::module::Ctx;

pub(super) const TOPIC: &str = "lens";

pub(super) enum Screen {
    Reading,
    Read {
        words: Arc<[Word]>,
        moves: Vec<Value>,
    },
    Failed(String),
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
        words: Result<Vec<Word>, String>,
    },
    CodesFound {
        generation: u64,
        codes: Vec<Code>,
    },
    AreaRead {
        generation: u64,
        id: u64,
        words: Result<Vec<Word>, String>,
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
        items: Result<Vec<Value>, TranslateError>,
    },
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
    pub steps: mpsc::UnboundedSender<Step>,
}

#[must_use]
pub(super) fn language_name(code: &str) -> &str {
    translate::LANGUAGES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or(code, |(_, name)| name)
}

fn send_if_open(steps: &mpsc::UnboundedSender<Step>, step: Step) {
    steps.send(step).ok();
}

impl Lens {
    pub(super) async fn run(ctx: Ctx) -> anyhow::Result<()> {
        let (steps, mut steps_rx) = mpsc::unbounded_channel();
        let dir = ctx.opts.dir.join("lens");
        let mut lens = Lens {
            ctx,
            dir,
            generation: 0,
            opened: None,
            steps,
        };
        lens.publish();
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
        let (shot, generation, steps) = (
            Arc::clone(&opened.shot),
            opened.generation,
            self.steps.clone(),
        );
        opened.tasks.push(self.ctx.spawn(async move {
            let scale = shot.scale();
            let words = ocr::read(shot.picture.clone())
                .await
                .map(|words| words.iter().map(|w| w.scaled_down(scale)).collect())
                .map_err(|e| e.to_string());
            send_if_open(&steps, Step::ScreenRead { generation, words });
        }));
        let (shot, steps) = (Arc::clone(&opened.shot), self.steps.clone());
        opened.tasks.push(self.ctx.spawn(async move {
            let scale = shot.scale();
            let mut codes = codes::scan(&shot.path).await;
            for code in &mut codes {
                code.bounds.left /= scale;
                code.bounds.top /= scale;
                code.bounds.right /= scale;
                code.bounds.bottom /= scale;
            }
            send_if_open(&steps, Step::CodesFound { generation, codes });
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
            Screen::Failed(_) => Arc::from(Vec::new()),
        };
        opened.overlay = Overlay::Working;
        let (shot, steps) = (Arc::clone(&opened.shot), self.steps.clone());
        let (generation, request) = (opened.generation, opened.overlay_request);
        opened.tasks.push(self.ctx.spawn(async move {
            let items = screen_translation::translated_screen(shot, words, language.clone()).await;
            let step = Step::ScreenTranslated {
                generation,
                request,
                language,
                items,
            };
            send_if_open(&steps, step);
        }));
    }

    fn take_step(&mut self, step: Step) {
        let Some(opened) = &mut self.opened else {
            return;
        };
        match step {
            Step::ScreenRead { generation, words } if generation == opened.generation => {
                opened.screen = match words {
                    Ok(words) => Screen::Read {
                        moves: word_moves::screen_words(&words),
                        words: Arc::from(words),
                    },
                    Err(error) => Screen::Failed(error),
                };
                if let Overlay::Waiting(language) = &opened.overlay {
                    let language = language.clone();
                    self.start_screen_translation(language);
                }
            }
            Step::CodesFound { generation, codes } if generation == opened.generation => {
                opened.codes = codes;
            }
            Step::AreaRead {
                generation,
                id,
                words,
                codes,
            } if generation == opened.generation => {
                if let Some(chosen) = opened.selection.as_mut().filter(|s| s.id == id) {
                    chosen.read(words, codes);
                }
            }
            Step::Translated {
                generation,
                id,
                answer,
            } if generation == opened.generation => {
                if opened.selection.as_ref().is_some_and(|s| s.id == id) {
                    opened.translation = Some(answer);
                }
            }
            Step::ScreenTranslated {
                generation,
                request,
                language,
                items,
            } if generation == opened.generation && request == opened.overlay_request => {
                self.show_screen_translation(&language, items);
            }
            _ => return,
        }
        self.publish();
    }

    fn show_screen_translation(
        &mut self,
        language: &str,
        items: Result<Vec<Value>, TranslateError>,
    ) {
        let Some(opened) = &mut self.opened else {
            return;
        };
        let note = match items {
            Ok(items) if !items.is_empty() => {
                opened.overlay = Overlay::Shown(items);
                return;
            }
            Ok(_) => format!(
                "Nothing to translate: the text is already in {}. Pick another language with the {} button or ⇧T.",
                language_name(language),
                language.to_uppercase()
            ),
            Err(error) => format!("Translation failed: {error}"),
        };
        opened.overlay = Overlay::Off;
        self.ctx.event(TOPIC, "lens.note", json!({ "text": note }));
    }

    pub(super) fn publish(&self) {
        let Some(opened) = &self.opened else {
            self.ctx
                .state(TOPIC, json!({"open": false, "languages": languages()}));
            return;
        };
        self.ctx.state(TOPIC, opened_json(opened));
    }
}

fn languages() -> Vec<Value> {
    translate::LANGUAGES
        .iter()
        .map(|(code, name)| json!({"code": code, "name": name}))
        .collect()
}

fn opened_json(opened: &Opened) -> Value {
    let (screen, screen_error, words) = match &opened.screen {
        Screen::Reading => ("reading", None, Vec::new()),
        Screen::Read { moves, .. } => ("ready", None, moves.clone()),
        Screen::Failed(error) => ("failed", Some(error.as_str()), Vec::new()),
    };
    let codes: Vec<Value> = opened
        .codes
        .iter()
        .map(|code| {
            let b = code.bounds;
            json!({
                "text": code.text, "link": selection::is_link(&code.text),
                "x": b.left, "y": b.top, "w": b.right - b.left, "h": b.bottom - b.top,
            })
        })
        .collect();
    let (overlay, items) = match &opened.overlay {
        Overlay::Off => ("off", Vec::new()),
        Overlay::Waiting(_) => ("waiting", Vec::new()),
        Overlay::Working => ("working", Vec::new()),
        Overlay::Shown(items) => ("shown", items.clone()),
    };
    json!({
        "open": true,
        "languages": languages(),
        "shot": opened.shot.json(),
        "screen": screen,
        "screenError": screen_error,
        "words": words,
        "codes": codes,
        "selection": opened.selection.as_ref().map(Selection::json),
        "translation": opened.translation,
        "overlay": {"state": overlay, "items": items},
    })
}
