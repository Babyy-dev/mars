use std::borrow::Cow;

use serde_json::Value;
use serde_json::json;

use super::act::Act;
use super::asked_source::Asking;
use super::row::Row;
use super::text;
use super::text::Letters;
use super::text::Text;
use super::text::Typos;
use crate::modules::hypr::KeyCombo;
use crate::util::py;

const GLYPH: &str = "\u{F030C}";
const WEIGHT: f64 = 0.8;
const KEYS_SHOWN: usize = 2;
const ASK: [&str; 12] = [
    "shortcut",
    "shortcuts",
    "keybind",
    "keybinds",
    "keybinding",
    "keybindings",
    "hotkey",
    "hotkeys",
    "binding",
    "bindings",
    "key",
    "keys",
];
const QUESTION: [&str; 15] = [
    "how", "do", "i", "can", "what", "whats", "is", "the", "take", "press", "does", "which",
    "with", "get", "open",
];
const LIST_SCORE: f64 = 50.0;
const LIST_STEP: f64 = 0.01;
const MIN_STEM_LETTERS: usize = 3;
const STEMMED_WEIGHT: f64 = 0.95;
const JOINED_WEIGHT: f64 = 0.95;
const KEYS_SEPARATOR: &str = "  ·  ";

#[derive(Clone, Debug)]
pub(super) struct Shortcut {
    description: String,
    keys: Vec<String>,
    shown: Vec<String>,
    fields: Vec<(Text, f64)>,
}

impl Shortcut {
    fn new(description: &str) -> Shortcut {
        let lowered = text::lower(description);
        let words = text::split(&lowered);
        let pairs: Vec<String> = words
            .windows(2)
            .map(|w| format!("{}{}", w[0], w[1]))
            .collect();
        Shortcut {
            description: description.into(),
            keys: vec![],
            shown: vec![],
            fields: vec![
                (Text::new(description), 1.0),
                (Text::new(&pairs.join(" ")), 0.95),
            ],
        }
    }

    fn only_on_labelled_keys(&self) -> bool {
        self.keys.iter().all(|k| k.starts_with("xf86"))
    }
}

#[must_use]
pub(super) fn load(binds: &Value) -> Vec<Shortcut> {
    let mut found: Vec<Shortcut> = Vec::new();
    for bind in binds.as_array().into_iter().flatten() {
        let flag = |k: &str| bind.get(k).is_some_and(py::truthy);
        if !flag("has_description") || flag("mouse") {
            continue;
        }
        let Some(combo) = KeyCombo::of(bind) else {
            continue;
        };
        let description = bind
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("");
        let index = if let Some(index) = found.iter().position(|s| s.description == description) {
            index
        } else {
            found.push(Shortcut::new(description));
            found.len() - 1
        };
        found[index].shown.push(combo.shown());
        found[index].keys.push(combo.config);
    }
    found
}

fn stem(word: &str) -> String {
    ["ing", "er", "ed", "s"]
        .iter()
        .find_map(|end| {
            word.strip_suffix(end)
                .filter(|stem| stem.chars().count() >= MIN_STEM_LETTERS)
        })
        .unwrap_or(word)
        .to_string()
}

struct Attempt<'terms> {
    terms: Cow<'terms, [String]>,
    weight: f64,
}

#[must_use]
pub(super) fn rows(shortcuts: &[Shortcut], words: &[String]) -> Vec<Row> {
    let asking = Asking::read(words, &ASK, &QUESTION);
    if asking.terms.is_empty() {
        return if asking.asked {
            listed(shortcuts)
        } else {
            vec![]
        };
    }
    if asking.too_short() {
        return vec![];
    }
    let attempts = attempts(&asking.terms);
    let mut found = Vec::new();
    for shortcut in shortcuts {
        if !asking.asked && shortcut.only_on_labelled_keys() {
            continue;
        }
        let Some(score) = best_attempt(&attempts, shortcut) else {
            continue;
        };
        if let Some(score) = asking.weighed(score, WEIGHT) {
            found.push(row(shortcut, score));
        }
    }
    asking.keep_best(&mut found);
    found
}

fn listed(shortcuts: &[Shortcut]) -> Vec<Row> {
    shortcuts
        .iter()
        .enumerate()
        .map(|(index, shortcut)| {
            let place = f64::from(u32::try_from(index).unwrap_or(u32::MAX));
            row(shortcut, LIST_SCORE - place * LIST_STEP)
        })
        .collect()
}

fn attempts(terms: &[String]) -> Vec<Attempt<'_>> {
    let stems = terms.iter().map(|t| stem(t)).collect();
    let joined = (terms.len() > 1).then(|| terms.concat());
    let mut attempts = vec![
        Attempt {
            terms: Cow::Borrowed(terms),
            weight: 1.0,
        },
        Attempt {
            terms: Cow::Owned(stems),
            weight: STEMMED_WEIGHT,
        },
    ];
    if let Some(joined) = joined {
        attempts.push(Attempt {
            terms: Cow::Owned(vec![joined]),
            weight: JOINED_WEIGHT,
        });
    }
    attempts
}

fn best_attempt(attempts: &[Attempt<'_>], shortcut: &Shortcut) -> Option<f64> {
    attempts
        .iter()
        .filter_map(|a| {
            text::best(
                &a.terms,
                &shortcut.fields,
                Letters::Adjacent,
                Typos::Refused,
            )
            .map(|s| s * a.weight)
        })
        .reduce(f64::max)
}

fn row(shortcut: &Shortcut, score: f64) -> Row {
    let keys: Vec<&str> = shortcut
        .shown
        .iter()
        .take(KEYS_SHOWN)
        .map(String::as_str)
        .collect();
    let mut row = Row::new(
        shortcut.description.clone(),
        &keys.join(KEYS_SEPARATOR),
        score,
        format!("shortcut:{}", shortcut.description),
    );
    row.glyph = GLYPH.into();
    row.act = shortcut
        .keys
        .first()
        .map(|keys| Act::command("hypr.run_binding", json!({"keys": keys})));
    row
}
