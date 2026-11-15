use std::sync::Arc;

use serde_json::{Value, json};

use super::ocr::Word;
use super::paragraphs::{self, Paragraph};
use super::shot::{Area, Shot};
use super::translate::{self, TranslateError};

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

fn hex(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

fn item(shot: &Shot, group: &Group, translated: &str) -> Value {
    let colours = paragraphs::colours(&shot.picture, shot.pixels_of(group.area));
    json!({
        "x": group.area.x, "y": group.area.y, "w": group.area.w, "h": group.area.h,
        "text": translated,
        "ground": hex(colours.ground),
        "ink": hex(colours.ink),
        "size": group.font_px,
    })
}

pub(super) async fn translated_screen(
    shot: Arc<Shot>,
    words: Arc<[Word]>,
    language: String,
) -> Result<Vec<Value>, TranslateError> {
    let groups: Vec<Group> = paragraphs::paragraphs(&words)
        .iter()
        .filter_map(group_of)
        .collect();
    if groups.is_empty() {
        return Ok(Vec::new());
    }
    let texts: Vec<String> = groups.iter().map(|g| g.text.clone()).collect();
    let outs = translate::translate_many(&texts, &language).await?;
    let changed: Vec<(Group, String)> = groups
        .into_iter()
        .zip(outs)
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
    Ok(items)
}
