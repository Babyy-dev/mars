use serde_json::Value;
use serde_json::json;

use super::act::Act;

pub(super) const NOTE_KEY: &str = "note";

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Row {
    pub title: String,
    pub kind: String,
    pub score: f64,
    pub sub: String,
    pub icon: Option<String>,
    pub glyph: String,
    pub swatch: String,
    pub confirm: String,
    pub running: bool,
    pub prose: bool,
    pub alt: bool,
    pub alt_hint: String,
    pub key: String,
    pub act: Option<Act>,
    pub alt_act: Option<Act>,
    pub app_used: Option<String>,
}

impl Row {
    #[must_use]
    pub(super) fn new(title: String, kind: &str, score: f64, key: String) -> Row {
        Row {
            title,
            kind: kind.to_string(),
            score,
            key,
            ..Row::default()
        }
    }
    #[must_use]
    pub(super) fn is_note(&self) -> bool {
        self.key == NOTE_KEY
    }

    #[must_use]
    pub(super) fn wire(&self) -> Value {
        let caption = if self.alt && !self.alt_hint.is_empty() {
            format!("{}   ⇧↵ {}", self.kind, self.alt_hint)
        } else {
            self.kind.clone()
        };
        let mut lead = json!({"running": self.running});
        match &self.icon {
            Some(i) if i.starts_with('/') => lead["path"] = json!(i),
            Some(i) => lead["icons"] = json!([i]),
            None => {}
        }
        if !self.swatch.is_empty() {
            lead["swatch"] = json!(self.swatch);
        }
        if !self.glyph.is_empty() {
            lead["glyph"] = json!(self.glyph);
        }
        if self.kind == "Symbol" {
            lead["symbol"] = json!(true);
        }
        json!({
            "id": self.key,
            "title": self.title,
            "sub": (!self.sub.is_empty()).then_some(&self.sub),
            "caption": caption,
            "alt_hint": (self.alt && !self.alt_hint.is_empty()).then_some(&self.alt_hint),
            "confirm": (!self.confirm.is_empty()).then_some(&self.confirm),
            "prose": self.prose,
            "note": self.is_note(),
            "lead": lead,
        })
    }
}
