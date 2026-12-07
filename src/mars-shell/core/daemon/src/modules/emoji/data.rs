use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::HashSet;
use std::io::BufRead;

use serde_json::Value;
use serde_json::json;

use crate::util::py;

struct Group {
    pub id: &'static str,
    pub title: &'static str,
}

const GROUPS: [Group; 9] = [
    Group {
        id: "smileys-emotion",
        title: "Smileys & Emotion",
    },
    Group {
        id: "people-body",
        title: "People & Body",
    },
    Group {
        id: "animals-nature",
        title: "Animals & Nature",
    },
    Group {
        id: "food-drink",
        title: "Food & Drink",
    },
    Group {
        id: "travel-places",
        title: "Travel & Places",
    },
    Group {
        id: "activities",
        title: "Activities",
    },
    Group {
        id: "objects",
        title: "Objects",
    },
    Group {
        id: "symbols",
        title: "Symbols",
    },
    Group {
        id: "flags",
        title: "Flags",
    },
];
const FREQUENT_TITLE: &str = "Frequently Used";
const SEARCH_TITLE: &str = "Search Results";
const PICK_TO_MIX_TITLE: &str = "Pick an Emoji to Mix";
const FREQUENT_MAX: usize = 27;
const USE_HALF_LIFE_SECONDS: f64 = 3.0 * 86400.0;
const USES_KEPT: usize = 20;
const OLD_RECENT_USE_APART_SECONDS: f64 = 60.0;
pub(super) const SKIN_TONES: std::ops::RangeInclusive<i64> = 1..=5;
const SUGGESTIONS_OFFERED: usize = 30;
const MOST_FRECENCY_BONUS: f64 = 4.0;
const VARIATION_SELECTOR: char = '\u{FE0F}';

const NAME_WORD_POINTS: usize = 0;
const TAG_WORD_POINTS: usize = 1;
const NAME_PREFIX_POINTS: usize = 2;
const TAG_PREFIX_POINTS: usize = 3;
const ANYWHERE_POINTS: usize = 6;

#[derive(Clone, Debug)]
pub(super) struct Emoji {
    pub base: String,
    pub group: String,
    pub name: String,
    pub name_words: Vec<String>,
    pub tag_words: Vec<String>,
    pub hay: String,
    pub tones: Vec<String>,
    pub order: usize,
}

impl Emoji {
    #[must_use]
    pub(super) fn glyph(&self, tone: i64) -> &str {
        let toned = usize::try_from(tone - 1)
            .ok()
            .and_then(|index| self.tones.get(index));
        toned.unwrap_or(&self.base)
    }
}

#[derive(Clone, Debug)]
pub(super) struct Kao {
    pub text: String,
    pub section: String,
    pub name: String,
    pub hay: String,
}

#[must_use]
pub(super) fn words(text: &str) -> Vec<String> {
    let spaced = text.to_lowercase().replace([':', ',', '-'], " ");
    py::split(&spaced).into_iter().map(String::from).collect()
}

#[must_use]
pub(super) fn without_variation_selectors(glyph: &str) -> String {
    glyph.replace(VARIATION_SELECTOR, "")
}

#[must_use]
pub(super) fn load_emoji(text: &str) -> Vec<Emoji> {
    let mut emoji = Vec::new();
    for (order, line) in py::splitlines(text).into_iter().enumerate() {
        let fields: Vec<&str> = line.split('\t').collect();
        let [glyph, group, subgroup, name, tags, tones] = fields[..] else {
            continue;
        };
        let name_words = words(name);
        let mut tag_words = words(tags);
        tag_words.extend(words(subgroup));
        let hay = name_words
            .iter()
            .chain(&tag_words)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(" ");
        emoji.push(Emoji {
            base: glyph.into(),
            group: group.into(),
            name: name.into(),
            name_words,
            tag_words,
            hay,
            tones: py::split(tones).into_iter().map(String::from).collect(),
            order,
        });
    }
    emoji
}

#[must_use]
pub(super) fn load_kaomoji(text: &str) -> Vec<Kao> {
    py::splitlines(text)
        .into_iter()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let [text, section, tags] = fields[..] else {
                return None;
            };
            Some(Kao {
                text: text.into(),
                section: section.into(),
                name: tags.into(),
                hay: format!("{section} {tags}").to_lowercase(),
            })
        })
        .collect()
}

fn term_points(emoji: &Emoji, term: &str) -> Option<usize> {
    if emoji.name_words.iter().any(|word| word == term) {
        Some(NAME_WORD_POINTS)
    } else if emoji.tag_words.iter().any(|word| word == term) {
        Some(TAG_WORD_POINTS)
    } else if emoji.name_words.iter().any(|word| word.starts_with(term)) {
        Some(NAME_PREFIX_POINTS)
    } else if emoji.tag_words.iter().any(|word| word.starts_with(term)) {
        Some(TAG_PREFIX_POINTS)
    } else if emoji.hay.contains(term) {
        Some(ANYWHERE_POINTS)
    } else {
        None
    }
}

#[must_use]
pub(super) fn score(emoji: &Emoji, terms: &[String]) -> Option<usize> {
    let mut total = emoji.name_words.len();
    for term in terms {
        total += term_points(emoji, term)?;
    }
    Some(total)
}

#[must_use]
pub(super) fn frecency(stamps: &[f64], now: f64) -> f64 {
    py::sum(
        stamps
            .iter()
            .map(|stamp| 0.5f64.powf((now - stamp) / USE_HALF_LIFE_SECONDS)),
    )
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct State {
    pub uses: BTreeMap<String, Vec<f64>>,
    pub tones: BTreeMap<String, i64>,
}

impl State {
    #[must_use]
    pub(super) fn tone(&self, emoji: &Emoji) -> i64 {
        self.tones.get(&emoji.base).copied().unwrap_or(0)
    }

    pub(super) fn count_use(&mut self, base: &str, now: f64) {
        let stamps = self.uses.entry(base.to_string()).or_default();
        stamps.push(now);
        let too_many = stamps.len().saturating_sub(USES_KEPT);
        stamps.drain(..too_many);
    }

    #[must_use]
    pub(super) fn saved(&self) -> String {
        json!({"uses": self.uses, "tones": self.tones}).to_string()
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "truncated toward zero as Python's int() does; out-of-range values saturate"
)]
#[must_use]
pub(super) fn int_toward_zero(number: f64) -> i64 {
    number.trunc() as i64
}

fn python_float(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::Bool(flag) => Some(if *flag { 1.0 } else { 0.0 }),
        Value::String(text) => py::float(text),
        _ => None,
    }
}

fn python_int(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.as_i64().or_else(|| {
            number
                .as_f64()
                .filter(|float| float.is_finite())
                .map(int_toward_zero)
        }),
        Value::Bool(flag) => Some(i64::from(*flag)),
        Value::String(text) => py::int(text),
        _ => None,
    }
}

#[must_use]
pub(super) fn load_state(raw: &str, now: f64) -> State {
    let Ok(Value::Object(saved)) = serde_json::from_str::<Value>(raw) else {
        return State::default();
    };
    let mut state = State::default();
    if let Some(Value::Object(uses)) = saved.get("uses") {
        for (base, stamps) in uses {
            let Value::Array(stamps) = stamps else {
                continue;
            };
            let all: Vec<f64> = stamps.iter().filter_map(python_float).collect();
            let kept = all[all.len().saturating_sub(USES_KEPT)..].to_vec();
            state.uses.insert(base.clone(), kept);
        }
    }
    if let Some(Value::Array(recent)) = saved.get("recent") {
        for (rank, base) in recent.iter().enumerate() {
            let Some(base) = base.as_str() else {
                continue;
            };
            let minutes_ago = rank as f64 + 1.0;
            state
                .uses
                .entry(base.to_string())
                .or_insert_with(|| vec![now - OLD_RECENT_USE_APART_SECONDS * minutes_ago]);
        }
    }
    if let Some(Value::Object(tones)) = saved.get("tones") {
        for (base, tone) in tones {
            if let Some(tone) = python_int(tone).filter(|tone| SKIN_TONES.contains(tone)) {
                state.tones.insert(base.clone(), tone);
            }
        }
    }
    state
}

struct MixesSpan {
    start: usize,
    end: usize,
}

pub(super) struct Kitchen {
    text: String,
    mixes_by_base: HashMap<String, MixesSpan>,
}

impl Kitchen {
    #[must_use]
    pub(super) fn parse(text: String) -> Kitchen {
        let mut mixes_by_base = HashMap::new();
        let mut line_start = 0;
        for line in text.split_inclusive('\n') {
            let body = line.strip_suffix('\n').unwrap_or(line);
            let line_end = line_start + body.len();
            let (base, mixes_start) = match body.find('\t') {
                Some(tab) => (&body[..tab], line_start + tab + 1),
                None => (body, line_end),
            };
            let span = MixesSpan {
                start: mixes_start,
                end: line_end,
            };
            mixes_by_base.insert(base.to_string(), span);
            line_start += line.len();
        }
        Kitchen {
            text,
            mixes_by_base,
        }
    }

    #[must_use]
    fn has(&self, base: &str) -> bool {
        self.mixes_by_base.contains_key(base)
    }

    #[must_use]
    fn mixes(&self, base: &str) -> &str {
        self.mixes_by_base
            .get(base)
            .map_or("", |span| &self.text[span.start..span.end])
    }
}

pub(super) fn kitchen_bases(reader: impl BufRead) -> HashSet<String> {
    let mut bases = HashSet::new();
    for line in reader.split(b'\n') {
        let Ok(line) = line else { break };
        let base = line.split(|&byte| byte == b'\t').next().unwrap_or_default();
        bases.insert(String::from_utf8_lossy(base).into_owned());
    }
    bases
}

#[must_use]
pub(super) fn mixable(kitchen_bases: Option<&HashSet<String>>, emoji: &Emoji) -> bool {
    kitchen_bases.is_none_or(|bases| bases.contains(&without_variation_selectors(&emoji.base)))
}

#[must_use]
pub(super) fn sticker_file_name(path: &str) -> String {
    format!("{}.png", path.replace('/', "_"))
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Item {
    Emoji(usize),
    Kao(usize),
    Mix { partner: usize, path: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SectionKind {
    Emoji,
    Kao,
    Mix,
}

impl SectionKind {
    #[must_use]
    pub(super) fn name(self) -> &'static str {
        match self {
            SectionKind::Emoji => "emoji",
            SectionKind::Kao => "kao",
            SectionKind::Mix => "mix",
        }
    }
}

pub(super) struct Section {
    pub title: String,
    pub kind: SectionKind,
    pub items: Vec<Item>,
}

impl Section {
    fn new(title: &str, kind: SectionKind, items: Vec<Item>) -> Section {
        Section {
            title: title.to_string(),
            kind,
            items,
        }
    }

    fn of_emoji(title: &str, emoji: impl IntoIterator<Item = usize>) -> Section {
        Section::new(
            title,
            SectionKind::Emoji,
            emoji.into_iter().map(Item::Emoji).collect(),
        )
    }

    fn of_kaomoji(title: &str, kaomoji: impl IntoIterator<Item = usize>) -> Section {
        Section::new(
            title,
            SectionKind::Kao,
            kaomoji.into_iter().map(Item::Kao).collect(),
        )
    }
}

pub(super) struct Asked<'query> {
    pub tab: &'query str,
    pub terms: &'query [String],
    pub kitchen: Option<&'query Kitchen>,
    pub base: Option<usize>,
}

pub(super) struct Suggestion {
    pub id: String,
    pub glyph: String,
    pub name: String,
}

pub(super) struct Data {
    pub emoji: Vec<Emoji>,
    pub kaomoji: Vec<Kao>,
    pub by_base: HashMap<String, usize>,
    pub by_bare_base: HashMap<String, usize>,
}

impl Data {
    #[must_use]
    pub(super) fn new(emoji: Vec<Emoji>, kaomoji: Vec<Kao>) -> Data {
        let by_base = emoji
            .iter()
            .enumerate()
            .map(|(index, emoji)| (emoji.base.clone(), index))
            .collect();
        let by_bare_base = emoji
            .iter()
            .enumerate()
            .map(|(index, emoji)| (without_variation_selectors(&emoji.base), index))
            .collect();
        Data {
            emoji,
            kaomoji,
            by_base,
            by_bare_base,
        }
    }

    #[must_use]
    fn frequent(&self, state: &State, now: f64) -> Vec<usize> {
        let mut ranked: Vec<(f64, &String)> = state
            .uses
            .iter()
            .filter(|(base, _)| self.by_base.contains_key(*base))
            .map(|(base, stamps)| (frecency(stamps, now), base))
            .collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(a.1)));
        ranked
            .into_iter()
            .take(FREQUENT_MAX)
            .map(|(_, base)| self.by_base[base])
            .collect()
    }

    fn searched(&self, among: impl Iterator<Item = usize>, terms: &[String]) -> Vec<usize> {
        let mut scored: Vec<(usize, usize, usize)> = among
            .filter_map(|index| {
                let emoji = &self.emoji[index];
                score(emoji, terms).map(|points| (points, emoji.order, index))
            })
            .collect();
        scored.sort_unstable();
        scored.into_iter().map(|(_, _, index)| index).collect()
    }

    #[must_use]
    pub(super) fn sections(&self, asked: &Asked, state: &State, now: f64) -> Vec<Section> {
        match asked.tab {
            "kaomoji" => self.kaomoji_sections(asked.terms),
            "kitchen" => asked
                .kitchen
                .map(|kitchen| self.kitchen_sections(kitchen, asked.base, asked.terms))
                .unwrap_or_default(),
            _ if !asked.terms.is_empty() => {
                let found = self.searched(0..self.emoji.len(), asked.terms);
                vec![Section::of_emoji(SEARCH_TITLE, found)]
            }
            tab => self.browsed_sections(tab, state, now),
        }
    }

    fn kaomoji_sections(&self, terms: &[String]) -> Vec<Section> {
        let all = 0..self.kaomoji.len();
        if !terms.is_empty() {
            let found = all.filter(|&index| {
                let hay = &self.kaomoji[index].hay;
                terms.iter().all(|term| hay.contains(term.as_str()))
            });
            return vec![Section::of_kaomoji(SEARCH_TITLE, found)];
        }
        let mut section_order: Vec<&str> = Vec::new();
        for kao in &self.kaomoji {
            if !section_order.contains(&kao.section.as_str()) {
                section_order.push(&kao.section);
            }
        }
        section_order
            .into_iter()
            .map(|title| {
                let members = all
                    .clone()
                    .filter(|&index| self.kaomoji[index].section == title);
                Section::of_kaomoji(title, members)
            })
            .collect()
    }

    fn kitchen_sections(
        &self,
        kitchen: &Kitchen,
        base: Option<usize>,
        terms: &[String],
    ) -> Vec<Section> {
        let Some(base) = base else {
            let bases = (0..self.emoji.len()).filter(|&index| {
                kitchen.has(&without_variation_selectors(&self.emoji[index].base))
            });
            let bases: Vec<usize> = if terms.is_empty() {
                bases.collect()
            } else {
                self.searched(bases, terms)
            };
            return vec![Section::of_emoji(PICK_TO_MIX_TITLE, bases)];
        };
        let base_glyph = &self.emoji[base].base;
        let mut mixes: Vec<Item> = Vec::new();
        for pair in py::split(kitchen.mixes(&without_variation_selectors(base_glyph))) {
            let Some((partner_glyph, path)) = pair.split_once('=') else {
                continue;
            };
            let Some(&partner) = self.by_bare_base.get(partner_glyph) else {
                continue;
            };
            if terms.is_empty() || score(&self.emoji[partner], terms).is_some() {
                mixes.push(Item::Mix {
                    partner,
                    path: path.to_string(),
                });
            }
        }
        mixes.sort_by_key(|mix| match mix {
            Item::Mix { partner, .. } => self.emoji[*partner].order,
            Item::Emoji(_) | Item::Kao(_) => usize::MAX,
        });
        let title = format!("{base_glyph}  + …");
        vec![Section::new(&title, SectionKind::Mix, mixes)]
    }

    fn browsed_sections(&self, tab: &str, state: &State, now: f64) -> Vec<Section> {
        let frequent = || Section::of_emoji(FREQUENT_TITLE, self.frequent(state, now));
        if tab == "frequent" {
            return vec![frequent()];
        }
        let mut sections = if tab == "all" {
            vec![frequent()]
        } else {
            Vec::new()
        };
        for group in GROUPS
            .iter()
            .filter(|group| tab == "all" || tab == group.id)
        {
            let members =
                (0..self.emoji.len()).filter(|&index| self.emoji[index].group == group.id);
            sections.push(Section::of_emoji(group.title, members));
        }
        sections
    }

    #[must_use]
    pub(super) fn suggest(&self, word: &str, state: &State, now: f64) -> Vec<Suggestion> {
        let terms = words(&word.replace('_', " "));
        if terms.is_empty() {
            return Vec::new();
        }
        let mut ranked: Vec<(f64, usize, usize, usize)> = Vec::new();
        for (index, emoji) in self.emoji.iter().enumerate() {
            let Some(points) = score(emoji, &terms) else {
                continue;
            };
            let stamps = state.uses.get(&emoji.base).map_or(&[][..], Vec::as_slice);
            let used = frecency(stamps, now).min(MOST_FRECENCY_BONUS);
            ranked.push((
                points as f64 - used,
                emoji.name.chars().count(),
                emoji.order,
                index,
            ));
        }
        ranked.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        ranked
            .into_iter()
            .take(SUGGESTIONS_OFFERED)
            .map(|(_, _, _, index)| {
                let emoji = &self.emoji[index];
                Suggestion {
                    id: emoji.base.clone(),
                    glyph: emoji.glyph(state.tone(emoji)).to_string(),
                    name: emoji.name.clone(),
                }
            })
            .collect()
    }
}
