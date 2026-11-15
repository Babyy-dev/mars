use std::sync::LazyLock;

use regex::Regex;

pub(super) use crate::util::py::split;

const EXACT: f64 = 100.0;
const PREFIX: f64 = 90.0;
pub(super) const WORD: f64 = 78.0;
const INITIALS: f64 = 72.0;
const INSIDE: f64 = 55.0;
const SCATTERED: f64 = 35.0;

#[must_use]
pub(super) fn lower(s: &str) -> String {
    if s.is_ascii() {
        s.to_ascii_lowercase()
    } else {
        s.to_lowercase()
    }
}

static ALNUM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[\p{L}\p{N}]$").expect("the letter-or-number pattern is a valid regex")
});

#[must_use]
fn py_alnum(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphanumeric()
    } else {
        ALNUM.is_match(c.encode_utf8(&mut [0; 4]))
    }
}

#[derive(Clone, Debug)]
pub(super) struct Text {
    pub lower: String,
    chars: Vec<char>,
    words: Vec<String>,
    initials: String,
}

impl Text {
    #[must_use]
    pub(super) fn new(text: &str) -> Text {
        let lower = lower(text);
        let words: Vec<String> = split(&lower.replace(['-', '_', '.'], " "))
            .into_iter()
            .map(String::from)
            .collect();
        let initials = words.iter().filter_map(|w| w.chars().next()).collect();
        Text {
            chars: lower.chars().collect(),
            lower,
            words,
            initials,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Letters {
    Adjacent,
    MayScatter,
}

#[must_use]
pub(super) fn text_score(word: &str, t: &Text, letters: Letters) -> Option<f64> {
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
    if letters == Letters::MayScatter && len > 2 && scattered(word, &t.chars) {
        return Some(SCATTERED);
    }
    None
}

fn scattered(word: &str, text: &[char]) -> bool {
    let letters: Vec<char> = word.chars().collect();
    let first_word_start = (0..text.len())
        .find(|&start| text[start] == letters[0] && (start == 0 || !py_alnum(text[start - 1])));
    let Some(start) = first_word_start else {
        return false;
    };
    let mut found = 0;
    for &ch in &text[start..] {
        if ch == letters[found] {
            found += 1;
            if found == letters.len() {
                return true;
            }
        }
    }
    false
}

#[must_use]
pub(super) fn best(words: &[String], fields: &[(Text, f64)], letters: Letters) -> Option<f64> {
    let mut total = 0.0;
    for word in words {
        let mut top: Option<f64> = None;
        for (field, (text, weight)) in fields.iter().enumerate() {
            let field_letters = if field == 0 {
                letters
            } else {
                Letters::Adjacent
            };
            if let Some(score) = text_score(word, text, field_letters) {
                let weighted = score * weight;
                top = Some(top.map_or(weighted, |t: f64| t.max(weighted)));
            }
        }
        total += top?;
    }
    Some(total / words.len() as f64)
}
