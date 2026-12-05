use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

use super::act::Act;
use super::act::LevelAct;
use super::row::Row;
use super::text;
use super::text::Letters;
use super::text::Text;
use super::text::Typos;

const VERBS: [(&str, &str); 27] = [
    ("on", "on"),
    ("enable", "on"),
    ("start", "on"),
    ("activate", "on"),
    ("off", "off"),
    ("disable", "off"),
    ("stop", "off"),
    ("deactivate", "off"),
    ("cancel", "off"),
    ("delete", "off"),
    ("remove", "off"),
    ("connect", "connect"),
    ("join", "connect"),
    ("pair", "connect"),
    ("disconnect", "disconnect"),
    ("leave", "disconnect"),
    ("unpair", "disconnect"),
    ("mute", "mute"),
    ("silence", "mute"),
    ("unmute", "unmute"),
    ("play", "play"),
    ("resume", "play"),
    ("pause", "pause"),
    ("next", "next"),
    ("skip", "next"),
    ("previous", "previous"),
    ("prev", "previous"),
];
pub(super) const FILLER: [&str; 20] = [
    "turn", "switch", "set", "to", "the", "my", "a", "an", "please", "toggle", "use", "at", "of",
    "for", "it", "and", "change", "make", "put", "go",
];
static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([0-9]{1,3})%?$").expect("a constant pattern"));
const WEIGHT: f64 = 1.03;
const VERB_BONUS: f64 = 6.0;
const STATED_WEIGHT: f64 = 0.9;
const TITLE_WEIGHT: f64 = 1.0;
const OTHER_NAMES_WEIGHT: f64 = 0.97;
const MAX_PERCENT: i64 = 100;

fn verb(word: &str) -> Option<&'static str> {
    VERBS
        .iter()
        .find(|(said, _)| *said == word)
        .map(|(_, verb)| *verb)
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Query {
    pub nouns: Vec<String>,
    pub verbs: BTreeSet<&'static str>,
    pub number: Option<i64>,
}

#[must_use]
pub(super) fn parse(words: &[String]) -> Query {
    let mut nouns = Vec::new();
    let mut verbs = BTreeSet::new();
    let mut number = None;
    for word in words {
        if let Some(digits) = NUMBER.captures(word) {
            number = digits[1].parse().ok();
        } else if let Some(verb) = verb(word) {
            verbs.insert(verb);
        } else if !FILLER.contains(&word.as_str()) {
            nouns.push(word.clone());
        }
    }
    Query {
        nouns,
        verbs,
        number,
    }
}

#[derive(Clone, Debug)]
pub(super) struct Thing {
    pub title: String,
    pub kind: String,
    pub glyph: String,
    pub sub: String,
    pub verbs: BTreeSet<&'static str>,
    pub stated: bool,
    pub weight: f64,
    pub takes_level: bool,
    pub level: Option<i64>,
    pub confirm: String,
    pub key: String,
    pub act: Act,
    pub level_act: Option<LevelAct>,
    fields: Vec<(Text, f64)>,
}

impl Thing {
    #[must_use]
    pub(super) fn new(title: String, kind: &str, other_names: &str) -> Thing {
        Thing {
            fields: vec![
                (Text::new(&title), TITLE_WEIGHT),
                (Text::new(other_names), OTHER_NAMES_WEIGHT),
            ],
            title,
            kind: kind.to_string(),
            glyph: String::new(),
            sub: String::new(),
            verbs: BTreeSet::new(),
            stated: false,
            weight: 1.0,
            takes_level: false,
            level: None,
            confirm: String::new(),
            key: String::new(),
            act: Act::nothing(),
            level_act: None,
        }
    }

    #[must_use]
    pub(super) fn glyph(mut self, glyph: &str) -> Thing {
        self.glyph = glyph.to_string();
        self
    }

    #[must_use]
    pub(super) fn sub(mut self, sub: String) -> Thing {
        self.sub = sub;
        self
    }

    #[must_use]
    pub(super) fn verbs(mut self, verbs: &[&'static str]) -> Thing {
        self.verbs = verbs.iter().copied().collect();
        self
    }

    #[must_use]
    pub(super) fn stated(mut self) -> Thing {
        self.stated = true;
        self
    }

    #[must_use]
    pub(super) fn weight(mut self, weight: f64) -> Thing {
        self.weight = weight;
        self
    }

    #[must_use]
    pub(super) fn level(mut self, now: Option<i64>, sets: LevelAct) -> Thing {
        self.takes_level = true;
        self.level = now;
        self.level_act = Some(sets);
        self
    }

    #[must_use]
    pub(super) fn act(mut self, act: Act) -> Thing {
        self.act = act;
        self
    }

    #[must_use]
    pub(super) fn confirm(mut self, confirm: String) -> Thing {
        self.confirm = confirm;
        self
    }

    #[must_use]
    pub(super) fn key(mut self, key: String) -> Thing {
        self.key = key;
        self
    }
}

#[must_use]
pub(super) fn matches(things: &[Thing], query: &Query) -> Vec<Row> {
    if query.nouns.is_empty() && query.verbs.is_empty() {
        return Vec::new();
    }
    let terms: Vec<String> = if query.nouns.is_empty() {
        query.verbs.iter().map(ToString::to_string).collect()
    } else {
        query.nouns.clone()
    };
    things
        .iter()
        .filter_map(|thing| {
            let verb_shared = query.verbs.intersection(&thing.verbs).next().is_some();
            if !answers(thing, query, verb_shared) {
                return None;
            }
            let score = text::best(&terms, &thing.fields, Letters::Adjacent, Typos::Refused)?;
            let score = if verb_shared {
                score + VERB_BONUS
            } else {
                score
            };
            let stated_weight = if thing.stated { STATED_WEIGHT } else { 1.0 };
            let score = score * (WEIGHT * thing.weight * stated_weight);
            Some(row(thing, score, query.number))
        })
        .collect()
}

fn answers(thing: &Thing, query: &Query, verb_shared: bool) -> bool {
    let does_another_verb = !query.verbs.is_empty() && !thing.verbs.is_empty() && !verb_shared;
    let states_without_its_verb = thing.stated && !verb_shared;
    let number_for_no_level =
        query.number.is_some() && !thing.takes_level && query.nouns.is_empty();
    !(does_another_verb || states_without_its_verb || number_for_no_level)
}

fn percent(n: i64) -> u8 {
    u8::try_from(n.clamp(0, MAX_PERCENT)).expect("a number clamped to 0..=100 fits a u8")
}

fn row(thing: &Thing, score: f64, number: Option<i64>) -> Row {
    let mut leveled_title = None;
    let mut leveled_act = None;
    if thing.takes_level {
        let asked = number.map(|n| n.clamp(0, MAX_PERCENT));
        leveled_title = match (asked, thing.level) {
            (Some(asked), Some(now)) => Some(format!("{} {now}% → {asked}%", thing.title)),
            (Some(asked), None) => Some(format!("{} → {asked}%", thing.title)),
            (None, Some(now)) => Some(format!("{} · {now}%", thing.title)),
            (None, None) => None,
        };
        if let (Some(n), Some(sets)) = (number, thing.level_act) {
            leveled_act = Some(sets.to_percent(percent(n)));
        }
    }
    let title = leveled_title.unwrap_or_else(|| thing.title.clone());
    let act = leveled_act.unwrap_or_else(|| thing.act.clone());
    let key = if thing.key.is_empty() {
        &thing.title
    } else {
        &thing.key
    };
    Row {
        title,
        kind: thing.kind.clone(),
        sub: thing.sub.clone(),
        glyph: thing.glyph.clone(),
        score,
        confirm: thing.confirm.clone(),
        key: format!("thing:{key}"),
        act: Some(act),
        ..Row::default()
    }
}
