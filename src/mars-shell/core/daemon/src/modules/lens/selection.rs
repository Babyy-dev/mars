use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Value, json};

use super::ocr::{self, Word};
use super::picture::{Picture, PixelArea};
use super::resample::Filter;
use super::shot::{Area, Shot};

const THUMB_SIDE: usize = 96;
const WORDS_PAD: f64 = 6.0;
const QUERY_MOST_CHARS: usize = 300;
const LENS_GLYPH: &str = "\u{f0977}";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Area,
    Words,
}

pub(super) struct Selection {
    pub id: u64,
    pub kind: Kind,
    pub picture: Arc<Picture>,
    pub thumb: PathBuf,
    pub query: String,
    pub reading: bool,
    pub text: String,
    pub error: Option<String>,
    pub meta: String,
    pub codes: Vec<String>,
}

#[must_use]
pub(super) fn thumbnail(picture: &Picture) -> Picture {
    let side = picture.width.min(picture.height);
    let left = (picture.width - side) / 2;
    let top = (picture.height - side) / 2;
    let square = picture.crop(PixelArea {
        left,
        top,
        right: left + side,
        bottom: top + side,
    });
    square.resized(THUMB_SIDE, THUMB_SIDE, Filter::Bicubic)
}

#[must_use]
pub(super) fn words_area(shot: &Shot, words: &[Word]) -> Area {
    let left = words.iter().map(|w| w.x).fold(f64::INFINITY, f64::min) - WORDS_PAD;
    let top = words.iter().map(|w| w.y).fold(f64::INFINITY, f64::min) - WORDS_PAD;
    let right = words
        .iter()
        .map(Word::right)
        .fold(f64::NEG_INFINITY, f64::max)
        + WORDS_PAD;
    let bottom = words
        .iter()
        .map(Word::bottom)
        .fold(f64::NEG_INFINITY, f64::max)
        + WORDS_PAD;
    let (left, top) = (left.max(0.0), top.max(0.0));
    Area {
        x: left,
        y: top,
        w: right.min(shot.width) - left,
        h: bottom.min(shot.height) - top,
    }
}

#[must_use]
pub(super) fn single_line(text: &str, most_chars: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").chars().take(most_chars).collect()
}

fn words_meta(count: usize) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} word{plural}")
}

impl Selection {
    #[must_use]
    pub(super) fn of_words(id: u64, picture: Picture, thumb: PathBuf, words: &[Word]) -> Selection {
        let text = ocr::text_of(words);
        Selection {
            id,
            kind: Kind::Words,
            picture: Arc::new(picture),
            thumb,
            query: single_line(&text, QUERY_MOST_CHARS),
            reading: false,
            meta: words_meta(words.len()),
            text,
            error: None,
            codes: Vec::new(),
        }
    }

    #[must_use]
    pub(super) fn of_area(id: u64, picture: Picture, thumb: PathBuf) -> Selection {
        Selection {
            id,
            kind: Kind::Area,
            picture: Arc::new(picture),
            thumb,
            query: String::new(),
            reading: true,
            text: String::new(),
            error: None,
            meta: String::new(),
            codes: Vec::new(),
        }
    }

    pub(super) fn read(&mut self, found: Result<Vec<Word>, String>, codes: Vec<String>) {
        self.reading = false;
        self.codes = codes;
        let size = format!("{}×{}", self.picture.width, self.picture.height);
        match found {
            Ok(words) => {
                let count = if words.is_empty() {
                    String::new()
                } else {
                    format!("{} words · ", words.len())
                };
                self.meta = format!("{count}{size} · {}", ocr::LANGUAGES);
                self.text = ocr::text_of(&words);
            }
            Err(error) => {
                self.meta = format!("{size} · {}", ocr::LANGUAGES);
                self.error = Some(error);
            }
        }
    }

    #[must_use]
    pub(super) fn json(&self) -> Value {
        let empty = if self.reading {
            "Reading text…".to_string()
        } else {
            format!("No text found. Try {LENS_GLYPH} Lens to search the image.")
        };
        let codes: Vec<Value> = self
            .codes
            .iter()
            .map(|code| json!({"text": code, "link": is_link(code)}))
            .collect();
        json!({
            "id": self.id,
            "kind": match self.kind { Kind::Area => "area", Kind::Words => "words" },
            "thumb": self.thumb.to_string_lossy(),
            "query": self.query,
            "reading": self.reading,
            "text": self.text,
            "empty": self.error.clone().unwrap_or(empty),
            "failed": self.error.is_some(),
            "meta": self.meta,
            "codes": codes,
        })
    }
}

#[must_use]
pub(super) fn is_link(text: &str) -> bool {
    text.starts_with("http://") || text.starts_with("https://")
}
