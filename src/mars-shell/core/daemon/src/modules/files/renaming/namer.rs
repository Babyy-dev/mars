use std::borrow::Cow;
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};

use jiff::civil::DateTime;
use regex::bytes::{NoExpand, Regex, RegexBuilder};

use super::super::naming;
use super::batch::{EntryKind, Item};
use super::facts::{Facts, Needs};
use super::rule::{Case, Change, DateFormat, Detail, NameEdit, Piece, Rule};

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const SEPARATOR_MARKS: &[char] = &['–', '-', '_', ','];
const WORD_STARTS_AFTER: &[char] = &['_', '-', '('];
const NO_DATE_TAKEN: &str = "No date taken, used date modified";
const NOTHING_TO_NAME_FROM: &str = "Nothing to name it from";
const FOLDERS_HAVE_NO_EXTENSION: &str = "Folders have no extension";

#[derive(Debug, thiserror::Error)]
#[error("That pattern isn't valid: {0}")]
pub(super) struct BadPattern(String);

pub(super) struct Namer {
    rule: Rule,
    finders: Vec<Option<Finder>>,
    needs: Needs,
}

struct Finder {
    pattern: Regex,
    replace: String,
    expands: bool,
    every: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Named {
    pub new_name: OsString,
    pub warns: Vec<String>,
    pub note: Option<String>,
}

enum Part {
    Typed(String),
    Found(Vec<u8>),
    Missing,
}

struct Filling<'run> {
    item: &'run Item,
    facts: &'run Facts,
    index: i64,
    warns: Vec<String>,
    missing: bool,
}

impl Namer {
    pub(super) fn new(rule: &Rule) -> Result<Namer, BadPattern> {
        let finders = rule
            .pieces
            .iter()
            .map(|piece| match piece {
                Piece::Detail(Detail::Name(edit)) => Finder::of(edit),
                Piece::Detail(_) | Piece::Text { .. } => Ok(None),
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Namer {
            rule: rule.clone(),
            finders,
            needs: Needs::of(rule),
        })
    }

    #[must_use]
    pub(super) fn rule(&self) -> &Rule {
        &self.rule
    }

    #[must_use]
    pub(super) fn needs(&self) -> Needs {
        self.needs
    }

    #[must_use]
    pub(super) fn named(&self, item: &Item, index: i64, facts: &Facts) -> Named {
        let is_folder = item.kind == EntryKind::Folder;
        if is_folder && self.rule.change == Change::Extension {
            return Named::kept(item, FOLDERS_HAVE_NO_EXTENSION);
        }
        let (stem, extension) = split_name(item.name.as_bytes(), is_folder);
        let part = self.changed_part(item);
        let mut filling = Filling {
            item,
            facts,
            index,
            warns: Vec::new(),
            missing: false,
        };
        let parts = self
            .rule
            .pieces
            .iter()
            .zip(&self.finders)
            .map(|(piece, finder)| filling.part_of(piece, finder.as_ref(), part))
            .collect();
        let joined = joined(parts);
        if filling.missing && joined.is_empty() {
            return Named::kept(item, NOTHING_TO_NAME_FROM);
        }
        let cased = cased(&joined, self.rule.case);
        let new_name = match self.rule.change {
            Change::Name => with_extension(&cased, extension),
            Change::Extension => with_extension(stem, &cased),
            Change::Both => cased,
        };
        Named {
            new_name: OsString::from_vec(new_name),
            warns: filling.warns,
            note: None,
        }
    }

    #[must_use]
    pub(super) fn changed_part<'item>(&self, item: &'item Item) -> &'item [u8] {
        let name = item.name.as_bytes();
        let (stem, extension) = split_name(name, item.kind == EntryKind::Folder);
        match self.rule.change {
            Change::Name => stem,
            Change::Extension => extension,
            Change::Both => name,
        }
    }
}

impl Finder {
    fn of(edit: &NameEdit) -> Result<Option<Finder>, BadPattern> {
        let Some(find) = edit.find.as_deref().filter(|find| !find.is_empty()) else {
            return Ok(None);
        };
        let source: Cow<'_, str> = if edit.regex {
            Cow::Borrowed(find)
        } else {
            Cow::Owned(regex::escape(find))
        };
        let pattern = RegexBuilder::new(&source)
            .case_insensitive(!edit.match_case)
            .build()
            .map_err(|error| BadPattern(reason_of(&error)))?;
        Ok(Some(Finder {
            pattern,
            replace: edit.replace.clone().unwrap_or_default(),
            expands: edit.regex,
            every: edit.every,
        }))
    }

    fn applied(&self, text: &[u8]) -> Vec<u8> {
        let limit = usize::from(!self.every);
        let replace = self.replace.as_bytes();
        let replaced = if self.expands {
            self.pattern.replacen(text, limit, replace)
        } else {
            self.pattern.replacen(text, limit, NoExpand(replace))
        };
        replaced.into_owned()
    }
}

fn reason_of(error: &regex::Error) -> String {
    let shown = error.to_string();
    let last = shown
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default();
    last.trim().trim_start_matches("error: ").to_owned()
}

impl Filling<'_> {
    fn part_of(&mut self, piece: &Piece, finder: Option<&Finder>, part: &[u8]) -> Part {
        let detail = match piece {
            Piece::Text { text } => return Part::Typed(text.clone()),
            Piece::Detail(detail) => detail,
        };
        let found = match detail {
            Detail::Name(_) => {
                Some(finder.map_or_else(|| part.to_vec(), |finder| finder.applied(part)))
            }
            Detail::Number(counter) => Some(counter.text_at(self.index).into_bytes()),
            Detail::Folder => Some(self.item.folder_name.as_bytes().to_vec()),
            Detail::Taken { format } => self
                .taken()
                .map(|moment| date_text(moment, *format).into_bytes()),
            _ => detail_text(detail, self.item, self.facts).map(String::into_bytes),
        };
        found.map_or_else(
            || {
                self.missed(detail);
                Part::Missing
            },
            Part::Found,
        )
    }

    fn taken(&mut self) -> Option<DateTime> {
        if let Some(taken) = self.facts.photo.taken {
            return Some(taken);
        }
        let modified = self.item.modified?;
        self.warn(NO_DATE_TAKEN.to_owned());
        Some(modified)
    }

    fn missed(&mut self, detail: &Detail) {
        self.missing = true;
        let what = match detail {
            Detail::Taken { .. } | Detail::Modified { .. } => "date",
            Detail::Camera => "camera",
            Detail::PictureSize => "picture size",
            Detail::Artist => "artist",
            Detail::Album => "album",
            Detail::Title => "title",
            Detail::Track => "track number",
            Detail::Name(_) | Detail::Number(_) | Detail::Folder => "name",
        };
        self.warn(format!("No {what} for this file"));
    }

    fn warn(&mut self, warning: String) {
        if !self.warns.contains(&warning) {
            self.warns.push(warning);
        }
    }
}

#[must_use]
pub(super) fn detail_text(detail: &Detail, item: &Item, facts: &Facts) -> Option<String> {
    let photo = &facts.photo;
    let song = &facts.song;
    match detail {
        Detail::Name(_) | Detail::Number(_) => None,
        Detail::Taken { format } => photo.taken.map(|moment| date_text(moment, *format)),
        Detail::Modified { format } => item.modified.map(|moment| date_text(moment, *format)),
        Detail::Folder => Some(item.folder_name.to_string_lossy().into_owned()),
        Detail::Camera => photo.camera.clone(),
        Detail::PictureSize => photo
            .size
            .map(|size| format!("{}×{}", size.width, size.height)),
        Detail::Artist => song.artist.clone(),
        Detail::Album => song.album.clone(),
        Detail::Title => song.title.clone(),
        Detail::Track => song.track.map(|track| format!("{track:02}")),
    }
}

impl Named {
    #[must_use]
    pub(super) fn takes_part(&self) -> bool {
        self.note.is_none()
    }

    fn kept(item: &Item, note: &str) -> Named {
        Named {
            new_name: item.name.clone(),
            warns: Vec::new(),
            note: Some(note.to_owned()),
        }
    }
}

#[must_use]
pub(super) fn split_name(name: &[u8], is_folder: bool) -> (&[u8], &[u8]) {
    let extension = if is_folder {
        b"".as_slice()
    } else {
        naming::extension_bytes(name)
    };
    if extension.is_empty() {
        return (name, b"");
    }
    (&name[..name.len() - extension.len() - 1], extension)
}

fn with_extension(stem: &[u8], extension: &[u8]) -> Vec<u8> {
    if extension.is_empty() {
        return stem.to_vec();
    }
    [stem, b".", extension].concat()
}

#[must_use]
pub(super) fn date_text(moment: DateTime, format: DateFormat) -> String {
    let (year, month, day) = (moment.year(), moment.month(), moment.day());
    let (hour, minute, second) = (moment.hour(), moment.minute(), moment.second());
    match format {
        DateFormat::Day => format!("{year:04}-{month:02}-{day:02}"),
        DateFormat::DayTime => {
            format!("{year:04}-{month:02}-{day:02} {hour:02}.{minute:02}.{second:02}")
        }
        DateFormat::Compact => {
            format!("{year:04}{month:02}{day:02}_{hour:02}{minute:02}{second:02}")
        }
        DateFormat::Long => {
            let month_name = MONTHS[usize::from(month.unsigned_abs()) - 1];
            format!("{day} {month_name} {year}")
        }
    }
}

enum Kept {
    Typed(String),
    Found(Vec<u8>),
}

fn joined(parts: Vec<Part>) -> Vec<u8> {
    let mut kept: Vec<Kept> = Vec::with_capacity(parts.len());
    let mut after_a_gap = false;
    for part in parts {
        match part {
            Part::Missing => after_a_gap = true,
            Part::Found(text) if text.is_empty() => after_a_gap = true,
            Part::Typed(text) => {
                let text = if after_a_gap {
                    text.trim_start_matches(is_separator)
                } else {
                    &text
                };
                if !text.is_empty() {
                    push_typed(&mut kept, text);
                    after_a_gap = false;
                }
            }
            Part::Found(text) => {
                kept.push(Kept::Found(text));
                after_a_gap = false;
            }
        }
    }
    if let Some(Kept::Typed(first)) = kept.first_mut() {
        *first = first.trim_start().to_owned();
    }
    if let Some(Kept::Typed(last)) = kept.last_mut() {
        let trimmed = if after_a_gap {
            last.trim_end_matches(is_separator)
        } else {
            last.trim_end()
        };
        *last = trimmed.to_owned();
    }
    kept.into_iter()
        .flat_map(|piece| match piece {
            Kept::Typed(text) => text.into_bytes(),
            Kept::Found(text) => text,
        })
        .collect()
}

fn push_typed(kept: &mut Vec<Kept>, text: &str) {
    match kept.last_mut() {
        Some(Kept::Typed(previous)) => previous.push_str(text),
        _ => kept.push(Kept::Typed(text.to_owned())),
    }
}

fn is_separator(letter: char) -> bool {
    letter.is_whitespace() || SEPARATOR_MARKS.contains(&letter)
}

struct Casing {
    case: Case,
    starts_a_word: bool,
    first_letter_seen: bool,
}

#[must_use]
pub(super) fn cased(name: &[u8], case: Case) -> Vec<u8> {
    let mut casing = Casing {
        case,
        starts_a_word: true,
        first_letter_seen: false,
    };
    let mut cased = Vec::with_capacity(name.len());
    for chunk in name.utf8_chunks() {
        cased.extend_from_slice(casing.applied(chunk.valid()).as_bytes());
        if !chunk.invalid().is_empty() {
            cased.extend_from_slice(chunk.invalid());
            casing.starts_a_word = false;
        }
    }
    cased
}

impl Casing {
    fn applied(&mut self, text: &str) -> String {
        match self.case {
            Case::Keep => text.to_owned(),
            Case::Lower => text.to_lowercase(),
            Case::Upper => text.to_uppercase(),
            Case::Title => self.title_cased(text),
            Case::Sentence => self.sentence_cased(text),
        }
    }

    fn title_cased(&mut self, text: &str) -> String {
        let mut titled = String::with_capacity(text.len());
        for letter in text.chars() {
            if self.starts_a_word && letter.is_alphabetic() {
                titled.extend(letter.to_uppercase());
            } else {
                titled.extend(letter.to_lowercase());
            }
            self.starts_a_word = letter.is_whitespace() || WORD_STARTS_AFTER.contains(&letter);
        }
        titled
    }

    fn sentence_cased(&mut self, text: &str) -> String {
        let mut sentence = String::with_capacity(text.len());
        for letter in text.chars() {
            if !self.first_letter_seen && letter.is_alphabetic() {
                sentence.extend(letter.to_uppercase());
                self.first_letter_seen = true;
            } else {
                sentence.extend(letter.to_lowercase());
            }
        }
        sentence
    }
}
