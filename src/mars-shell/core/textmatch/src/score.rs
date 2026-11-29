use crate::text::Text;
use crate::typo;

const EXACT: f64 = 100.0;
const PREFIX: f64 = 90.0;
pub const WORD: f64 = 78.0;
const INITIALS: f64 = 72.0;
const INSIDE: f64 = 55.0;
const SCATTERED: f64 = 35.0;
const TYPO: f64 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Letters {
    Adjacent,
    MayScatter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typos {
    Refused,
    Forgiven,
}

#[must_use]
pub fn text_score(word: &str, t: &Text, letters: Letters, typos: Typos) -> Option<f64> {
    if word.is_empty() || t.lower.is_empty() {
        return None;
    }
    if t.lower == word {
        return Some(EXACT);
    }
    if t.lower.starts_with(word) {
        return Some(PREFIX);
    }
    if t.words.iter().any(|w| w.starts_with(word)) {
        return Some(WORD);
    }
    let len = word.chars().count();
    if len > 1 && t.initials.starts_with(word) {
        return Some(INITIALS);
    }
    if t.lower.contains(word) {
        return Some(INSIDE);
    }
    if letters == Letters::MayScatter && len > 2 && t.has_scattered(word) {
        return Some(SCATTERED);
    }
    if typos == Typos::Forgiven && typo::near_a_word(word, &t.words) {
        return Some(TYPO);
    }
    None
}

#[must_use]
pub fn best(
    words: &[String],
    fields: &[(Text, f64)],
    letters: Letters,
    typos: Typos,
) -> Option<f64> {
    if words.is_empty() {
        return None;
    }
    let mut total = 0.0;
    for word in words {
        let mut top: Option<f64> = None;
        for (field, (text, weight)) in fields.iter().enumerate() {
            let (field_letters, field_typos) = if field == 0 {
                (letters, typos)
            } else {
                (Letters::Adjacent, Typos::Refused)
            };
            if let Some(score) = text_score(word, text, field_letters, field_typos) {
                let weighted = score * weight;
                top = Some(top.map_or(weighted, |t: f64| t.max(weighted)));
            }
        }
        total += top?;
    }
    Some(total / words.len() as f64)
}
