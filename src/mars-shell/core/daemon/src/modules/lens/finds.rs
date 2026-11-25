use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

const MOST_FINDS: usize = 6;
const FEWEST_PHONE_DIGITS: usize = 10;
const MOST_PHONE_DIGITS: usize = 15;
const TRAILING_PUNCTUATION: &[char] = &['.', ',', ';', ':', '!', '?', ')', ']', '}', '\'', '"'];

static LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\b(?:https?://|www\.)[^\s<>"'`]+"#).expect("the link pattern is valid")
});
static EMAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b[a-z0-9._%+-]+@[a-z0-9-]+(?:\.[a-z0-9-]+)*\.[a-z]{2,}\b")
        .expect("the email pattern is valid")
});
static PHONE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:\+|\b)\d[\d ().-]{6,}\d\b").expect("the phone pattern is valid")
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Code,
    Link,
    Email,
    Phone,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Find {
    pub text: String,
    pub kind: Kind,
}

impl Find {
    #[must_use]
    pub(super) fn code(text: String) -> Find {
        Find {
            text,
            kind: Kind::Code,
        }
    }

    fn uri(&self) -> Option<String> {
        match self.kind {
            Kind::Code | Kind::Link if is_link(&self.text) => Some(self.text.clone()),
            Kind::Link => Some(format!("https://{}", self.text)),
            Kind::Email => Some(format!("mailto:{}", self.text)),
            Kind::Code | Kind::Phone => None,
        }
    }

    #[must_use]
    pub(super) fn json(&self) -> Value {
        let kind = match self.kind {
            Kind::Code => "code",
            Kind::Link => "link",
            Kind::Email => "email",
            Kind::Phone => "phone",
        };
        json!({"text": self.text, "kind": kind, "uri": self.uri()})
    }
}

#[must_use]
pub(super) fn is_link(text: &str) -> bool {
    text.starts_with("http://") || text.starts_with("https://")
}

fn trimmed(found: &str) -> &str {
    found.trim_end_matches(TRAILING_PUNCTUATION)
}

fn is_phone(found: &str) -> bool {
    let digits = found.chars().filter(char::is_ascii_digit).count();
    (FEWEST_PHONE_DIGITS..=MOST_PHONE_DIGITS).contains(&digits)
}

#[must_use]
pub(super) fn finds_in(text: &str, codes: &[String]) -> Vec<Find> {
    let links = LINK
        .find_iter(text)
        .map(|m| (trimmed(m.as_str()), Kind::Link));
    let emails = EMAIL.find_iter(text).map(|m| (m.as_str(), Kind::Email));
    let phones = PHONE
        .find_iter(text)
        .map(|m| (m.as_str().trim(), Kind::Phone))
        .filter(|(phone, _)| is_phone(phone));
    let mut out: Vec<Find> = codes.iter().cloned().map(Find::code).collect();
    for (found, kind) in links.chain(emails).chain(phones) {
        if out.len() == MOST_FINDS {
            break;
        }
        if !out.iter().any(|f| f.text.contains(found)) {
            out.push(Find {
                text: found.to_string(),
                kind,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<(String, Kind)> {
        finds_in(text, &[])
            .into_iter()
            .map(|f| (f.text, f.kind))
            .collect()
    }

    #[test]
    fn finds_links_emails_and_phones() {
        let found = kinds(
            "See https://example.com/a?b=1. or www.rust-lang.org, mail ana@mail.example.in, call +1 555 555 0100.",
        );
        assert_eq!(
            found,
            [
                ("https://example.com/a?b=1".into(), Kind::Link),
                ("www.rust-lang.org".into(), Kind::Link),
                ("ana@mail.example.in".into(), Kind::Email),
                ("+1 555 555 0100".into(), Kind::Phone),
            ]
        );
    }

    #[test]
    fn dates_and_short_numbers_are_not_phones() {
        assert!(kinds("on 2026-11-24 at 10:30, order 12345678").is_empty());
    }

    #[test]
    fn opens_what_it_can() {
        let found = finds_in("www.rust-lang.org a@b.io", &["plain words".into()]);
        let uris: Vec<Value> = found.iter().map(|f| f.json()["uri"].clone()).collect();
        assert_eq!(
            uris,
            [
                Value::Null,
                json!("https://www.rust-lang.org"),
                json!("mailto:a@b.io")
            ]
        );
    }
}
