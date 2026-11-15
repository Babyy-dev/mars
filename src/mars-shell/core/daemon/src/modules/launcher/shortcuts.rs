use std::cmp::Ordering;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;
use serde_json::json;

use super::act::Act;
use super::row::Row;
use super::text;
use super::text::Letters;
use super::text::Text;
use super::text::WORD;
use super::things::FILLER;
use crate::util::py;

const GLYPH: &str = "\u{F030C}";
const WEIGHT: f64 = 0.8;
const ASKED_WEIGHT: f64 = 1.05;
const UNASKED_MAX: usize = 3;
const WORD_OR_BETTER: f64 = WORD * 0.95;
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
const MODS: [(i64, &str, &str); 4] = [
    (64, "SUPER", "Super"),
    (4, "CTRL", "Ctrl"),
    (8, "ALT", "Alt"),
    (1, "SHIFT", "Shift"),
];
const KEY_NAMES: [(&str, &str); 27] = [
    ("return", "Enter"),
    ("grave", "`"),
    ("period", "."),
    ("comma", ","),
    ("slash", "/"),
    ("space", "Space"),
    ("backspace", "Backspace"),
    ("tab", "Tab"),
    ("escape", "Esc"),
    ("delete", "Delete"),
    ("print", "Print"),
    ("left", "←"),
    ("right", "→"),
    ("up", "↑"),
    ("down", "↓"),
    ("xf86audioraisevolume", "Volume Up"),
    ("xf86audiolowervolume", "Volume Down"),
    ("xf86audiomute", "Mute"),
    ("xf86audiomicmute", "Mic Mute"),
    ("xf86audioplay", "Play"),
    ("xf86audiopause", "Pause"),
    ("xf86audionext", "Next"),
    ("xf86audioprev", "Previous"),
    ("xf86monbrightnessup", "Brightness Up"),
    ("xf86monbrightnessdown", "Brightness Down"),
    ("xf86poweroff", "Power"),
    ("xf86touchpadtoggle", "Touchpad"),
];
const LIST_SCORE: f64 = 50.0;
const LIST_STEP: f64 = 0.01;
const MIN_UNASKED_LETTERS: usize = 3;
const MIN_STEM_LETTERS: usize = 3;
const STEMMED_WEIGHT: f64 = 0.95;
const JOINED_WEIGHT: f64 = 0.95;
const KEYS_SEPARATOR: &str = "  ·  ";
const DIGIT_ROW_KEYCODES: std::ops::RangeInclusive<i64> = 10..=19;
const MINUS_KEYCODE: i64 = 20;
const EQUALS_KEYCODE: i64 = 21;
static XF86_PARTS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Z][a-z]*|\d+").expect("a constant pattern"));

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
        if !flag("has_description") || flag("mouse") || flag("release") || flag("submap") {
            continue;
        }
        let key = key_of(bind);
        if key.is_empty() || key.starts_with("switch:") {
            continue;
        }
        let modmask = bind.get("modmask").and_then(Value::as_i64).unwrap_or(0);
        let mods: Vec<&(i64, &str, &str)> = MODS
            .iter()
            .filter(|(bit, _, _)| modmask & bit != 0)
            .collect();
        let mut keys: Vec<&str> = mods.iter().map(|(_, config, _)| *config).collect();
        let lowered_key = text::lower(&key);
        keys.push(&lowered_key);
        let mut shown: Vec<String> = mods.iter().map(|(_, _, read)| read.to_string()).collect();
        shown.push(key_name(&key));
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
        found[index].keys.push(keys.join("+"));
        found[index].shown.push(shown.join("+"));
    }
    found
}

fn key_of(bind: &Value) -> String {
    let key = bind.get("key").and_then(Value::as_str).unwrap_or("");
    if !key.is_empty() {
        return key.to_string();
    }
    bind.get("keycode")
        .and_then(Value::as_i64)
        .filter(|code| *code != 0)
        .map_or_else(String::new, |code| format!("code:{code}"))
}

fn key_name(key: &str) -> String {
    let lowered = text::lower(key);
    if let Some(code) = lowered
        .strip_prefix("code:")
        .and_then(|c| c.parse::<i64>().ok())
    {
        match code {
            code if DIGIT_ROW_KEYCODES.contains(&code) => {
                return ((code - DIGIT_ROW_KEYCODES.start() + 1) % 10).to_string();
            }
            MINUS_KEYCODE => return "-".into(),
            EQUALS_KEYCODE => return "=".into(),
            _ => {}
        }
    }
    if let Some((_, name)) = KEY_NAMES.iter().find(|(n, _)| *n == lowered) {
        return name.to_string();
    }
    if lowered.starts_with("xf86") {
        let rest: String = key.chars().skip(4).collect();
        let parts: Vec<&str> = XF86_PARTS.find_iter(&rest).map(|m| m.as_str()).collect();
        return if parts.is_empty() {
            key.to_string()
        } else {
            parts.join(" ")
        };
    }
    if key.chars().count() == 1 {
        key.to_uppercase()
    } else {
        capitalize(key)
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f
            .to_uppercase()
            .chain(c.flat_map(char::to_lowercase))
            .collect(),
        None => String::new(),
    }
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

struct Attempt {
    terms: Vec<String>,
    weight: f64,
}

#[must_use]
pub(super) fn rows(shortcuts: &[Shortcut], words: &[String]) -> Vec<Row> {
    let asked = words.iter().any(|w| ASK.contains(&w.as_str()));
    let terms: Vec<String> = words
        .iter()
        .filter(|w| {
            !ASK.contains(&w.as_str())
                && !QUESTION.contains(&w.as_str())
                && !FILLER.contains(&w.as_str())
        })
        .cloned()
        .collect();
    if terms.is_empty() {
        return if asked { listed(shortcuts) } else { vec![] };
    }
    let letters: usize = terms.iter().map(|t| t.chars().count()).sum();
    if !asked && letters < MIN_UNASKED_LETTERS {
        return vec![];
    }
    let attempts = attempts(terms);
    let mut found = Vec::new();
    for shortcut in shortcuts {
        if !asked && shortcut.only_on_labelled_keys() {
            continue;
        }
        let Some(score) = best_attempt(&attempts, shortcut) else {
            continue;
        };
        if asked {
            found.push(row(shortcut, score * ASKED_WEIGHT));
        } else if score >= WORD_OR_BETTER {
            found.push(row(shortcut, score * WEIGHT));
        }
    }
    found.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(Ordering::Equal));
    if !asked {
        found.truncate(UNASKED_MAX);
    }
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

fn attempts(terms: Vec<String>) -> Vec<Attempt> {
    let stems = terms.iter().map(|t| stem(t)).collect();
    let joined = (terms.len() > 1).then(|| terms.concat());
    let mut attempts = vec![
        Attempt { terms, weight: 1.0 },
        Attempt {
            terms: stems,
            weight: STEMMED_WEIGHT,
        },
    ];
    if let Some(joined) = joined {
        attempts.push(Attempt {
            terms: vec![joined],
            weight: JOINED_WEIGHT,
        });
    }
    attempts
}

fn best_attempt(attempts: &[Attempt], shortcut: &Shortcut) -> Option<f64> {
    attempts
        .iter()
        .filter_map(|a| {
            text::best(&a.terms, &shortcut.fields, Letters::Adjacent).map(|s| s * a.weight)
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
