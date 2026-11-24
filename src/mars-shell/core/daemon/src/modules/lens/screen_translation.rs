use std::sync::Arc;

use serde_json::{Value, json};

use super::ocr::Word;
use super::paragraphs::{self, Paragraph};
use super::shot::{Area, Shot};
use super::translate::{self, TranslateError};
use crate::util::colour;

const LEAST_LETTERS: usize = 2;

struct Group {
    area: Area,
    text: String,
    font_px: f64,
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    if values.len() % 2 == 1 {
        values[mid]
    } else {
        f64::midpoint(values[mid - 1], values[mid])
    }
}

fn group_of(paragraph: &Paragraph) -> Option<Group> {
    let words: Vec<&str> = paragraph.words.iter().map(|w| w.text.as_str()).collect();
    let text = words.join(" ");
    if text.chars().filter(|c| c.is_alphabetic()).count() < LEAST_LETTERS {
        return None;
    }
    let b = paragraph.bounds;
    Some(Group {
        area: Area {
            x: b.left,
            y: b.top,
            w: b.right - b.left,
            h: b.bottom - b.top,
        },
        text,
        font_px: median(paragraph.words.iter().map(|w| w.h).collect()),
    })
}

fn item(shot: &Shot, group: &Group, translated: &str) -> Value {
    let colours = paragraphs::colours(&shot.picture, shot.pixels_of(group.area));
    json!({
        "x": group.area.x, "y": group.area.y, "w": group.area.w, "h": group.area.h,
        "text": translated,
        "ground": colour::hex(colours.ground),
        "ink": colour::hex(colours.ink),
        "size": group.font_px,
    })
}

pub(super) struct LaidOver {
    pub items: Vec<Value>,
    pub failure: Option<TranslateError>,
}

pub(super) async fn translated_screen(
    shot: Arc<Shot>,
    words: Arc<[Word]>,
    language: String,
) -> Result<LaidOver, TranslateError> {
    let groups: Vec<Group> = paragraphs::paragraphs(&words)
        .iter()
        .filter_map(group_of)
        .collect();
    if groups.is_empty() {
        return Ok(LaidOver {
            items: Vec::new(),
            failure: None,
        });
    }
    let texts: Vec<String> = groups.iter().map(|g| g.text.clone()).collect();
    let translated = translate::translate_many(&texts, &language).await?;
    let changed: Vec<(Group, String)> = groups
        .into_iter()
        .zip(translated.texts)
        .filter_map(|(group, out)| {
            let out = out?;
            (!translate::same_text(&out, &group.text)).then_some((group, out))
        })
        .collect();
    let items = tokio::task::spawn_blocking(move || {
        changed
            .iter()
            .map(|(group, out)| item(&shot, group, out))
            .collect()
    })
    .await
    .map_err(|e| TranslateError::Failed(e.to_string()))?;
    Ok(LaidOver {
        items,
        failure: translated.failure,
    })
}
