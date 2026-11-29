use std::sync::LazyLock;

use regex::Regex;

static LETTER_OR_NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[\p{L}\p{N}]$").expect("the letter-or-number pattern is a valid regex")
});

#[must_use]
pub fn lower(s: &str) -> String {
    if s.is_ascii() {
        s.to_ascii_lowercase()
    } else {
        s.to_lowercase()
    }
}

#[must_use]
pub fn split(s: &str) -> Vec<&str> {
    s.split(separates_words).filter(|w| !w.is_empty()).collect()
}

fn separates_words(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

fn letter_or_number(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphanumeric()
    } else {
        LETTER_OR_NUMBER.is_match(c.encode_utf8(&mut [0; 4]))
    }
}

#[derive(Clone, Debug)]
pub struct Text {
    pub(crate) lower: String,
    pub(crate) words: Vec<String>,
    pub(crate) initials: String,
}

impl Text {
    #[must_use]
    pub fn new(text: &str) -> Text {
        let lower = lower(text);
        let words: Vec<String> = split(&lower.replace(['-', '_', '.'], " "))
            .into_iter()
            .map(String::from)
            .collect();
        let initials = words.iter().filter_map(|w| w.chars().next()).collect();
        Text {
            lower,
            words,
            initials,
        }
    }

    pub(crate) fn has_scattered(&self, word: &str) -> bool {
        let mut letters = word.chars();
        let Some(first) = letters.next() else {
            return false;
        };
        let Some(start) = self.first_word_start(first) else {
            return false;
        };
        let mut wanted = letters.next();
        for c in self.lower[start + first.len_utf8()..].chars() {
            let Some(letter) = wanted else {
                break;
            };
            if c == letter {
                wanted = letters.next();
            }
        }
        wanted.is_none()
    }

    fn first_word_start(&self, first: char) -> Option<usize> {
        let mut previous = None;
        for (at, c) in self.lower.char_indices() {
            if c == first && previous.is_none_or(|p| !letter_or_number(p)) {
                return Some(at);
            }
            previous = Some(c);
        }
        None
    }
}
