use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::act::Act;
use super::row::NOTE_KEY;
use super::row::Row;
use super::settings::py_title;
use crate::util::py;
use mars_fetch::http;
use mars_fetch::http::Http;
use mars_fetch::http::HttpErr;
use mars_fetch::http::Quoting;

const DEFINE_PREFIX: &str = ":def ";
const DEFINE_URL: &str = "https://api.dictionaryapi.dev/api/v2/entries/en/";
const TRANSLATE_URL: &str = "https://translate.googleapis.com/translate_a/single?client=gtx&dt=t";
const FALLBACK_URL: &str = "https://clients5.google.com/translate_a/t?client=dict-chrome-ex";
const ANY_LANGUAGE: &str = "auto";
const NOT_SOURCE_LANGUAGES: [&str; 2] = ["sh", "def"];
const TRIES: usize = 3;
const DEFINITIONS_SHOWN: usize = 6;
const SCORE: f64 = 100.0;
const NOT_FOUND: u16 = 404;
const TOO_MANY_REQUESTS: u16 = 429;
const SERVER_ERRORS: u16 = 500;
const GLYPH_DEFINE: &str = "\u{f02d}";
const GLYPH_TRANSLATE: &str = "\u{f05ca}";
static TRANSLATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^:(?:([a-z]{2,3}(?:-[A-Za-z]{2,4})?)>)?([a-z]{2,3}(?:-[A-Za-z]{2,4})?)\s+(.+)$")
        .expect("the translation pattern is a valid regex")
});

enum Failure {
    Http(HttpErr),
    Garbled(String),
}

struct Asked<'text> {
    source: &'text str,
    target: &'text str,
    text: &'text str,
}

#[must_use]
pub(super) fn prefixed(text: &str) -> bool {
    text.starts_with(DEFINE_PREFIX) || translation(text).is_some()
}

fn translation(text: &str) -> Option<Asked<'_>> {
    let found = TRANSLATE.captures(text)?;
    let target = found.get(2)?.as_str();
    if NOT_SOURCE_LANGUAGES.contains(&target) {
        return None;
    }
    Some(Asked {
        source: found.get(1).map_or(ANY_LANGUAGE, |source| source.as_str()),
        target,
        text: py::strip(found.get(3)?.as_str()),
    })
}

#[must_use]
pub(super) fn rows(http: &dyn Http, text: &str) -> Vec<Row> {
    let answer = if let Some(word) = text.strip_prefix(DEFINE_PREFIX) {
        define(http, py::strip(word))
    } else if let Some(asked) = translation(text) {
        translate(http, &asked)
    } else {
        return vec![];
    };
    answer.unwrap_or_else(|failure| vec![failed(&failure)])
}

fn failed(failure: &Failure) -> Row {
    let why = match failure {
        Failure::Http(HttpErr::Status(code)) => format!("HTTP {code}"),
        Failure::Http(error @ HttpErr::TooLarge(_)) => error.to_string(),
        Failure::Http(HttpErr::Offline(why) | HttpErr::Broken(why)) | Failure::Garbled(why) => {
            why.clone()
        }
    };
    note("Couldn't look that up", why)
}

fn note(title: &str, sub: String) -> Row {
    let mut row = Row::new(title.to_string(), "", SCORE, NOTE_KEY.to_string());
    row.sub = sub;
    row
}

fn get(http: &dyn Http, url: &str) -> Result<Value, Failure> {
    let mut tries = 1;
    loop {
        match http.get(url) {
            Err(HttpErr::Status(code)) if code >= SERVER_ERRORS && tries < TRIES => tries += 1,
            Err(failure) => return Err(Failure::Http(failure)),
            Ok(body) => {
                return serde_json::from_slice(&body).map_err(|e| Failure::Garbled(e.to_string()));
            }
        }
    }
}

fn define(http: &dyn Http, word: &str) -> Result<Vec<Row>, Failure> {
    if word.is_empty() {
        return Ok(vec![]);
    }
    let url = format!("{DEFINE_URL}{}", http::quote(word, Quoting::Path));
    let entries = match get(http, &url) {
        Err(Failure::Http(HttpErr::Status(NOT_FOUND))) => {
            return Ok(vec![note("No definition found", String::new())]);
        }
        answer => answer?,
    };
    let meanings = entries
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry["meanings"].as_array())
        .flatten();
    let mut out = Vec::new();
    for meaning in meanings {
        let kind = py_title(meaning["partOfSpeech"].as_str().unwrap_or_default());
        for definition in meaning["definitions"].as_array().into_iter().flatten() {
            let Some(text) = definition["definition"].as_str().filter(|t| !t.is_empty()) else {
                continue;
            };
            let rank = out.len();
            let mut row = Row::new(
                text.to_string(),
                &kind,
                SCORE - rank as f64,
                format!("def:{rank}"),
            );
            row.sub = definition["example"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            row.glyph = GLYPH_DEFINE.into();
            row.prose = true;
            row.act = Some(Act::copy(text));
            out.push(row);
        }
    }
    out.truncate(DEFINITIONS_SHOWN);
    Ok(out)
}

fn translate(http: &dyn Http, asked: &Asked) -> Result<Vec<Row>, Failure> {
    let languages = format!("&sl={}&tl={}", asked.source, asked.target);
    let text = format!("&q={}", http::quote(asked.text, Quoting::Form));
    let (translated, found) = match get(http, &format!("{TRANSLATE_URL}{languages}{text}")) {
        Err(Failure::Http(HttpErr::Status(TOO_MANY_REQUESTS))) => {
            let answer = get(http, &format!("{FALLBACK_URL}{languages}{text}"))?;
            fallback_translation(&answer, asked.source)
        }
        answer => translation_of(&answer?, asked.source),
    };
    if translated.is_empty() {
        return Ok(vec![]);
    }
    let mut row = Row::new(
        translated.clone(),
        "Translation",
        SCORE,
        "translate".to_string(),
    );
    row.sub = format!("{found} → {}", asked.target);
    row.glyph = GLYPH_TRANSLATE.into();
    row.prose = true;
    row.act = Some(Act::copy(&translated));
    Ok(vec![row])
}

fn translation_of(answer: &Value, source: &str) -> (String, String) {
    let translated = answer[0]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| part[0].as_str())
        .collect();
    let found = answer[2].as_str().unwrap_or(source).to_string();
    (translated, found)
}

fn fallback_translation(answer: &Value, source: &str) -> (String, String) {
    let first = &answer[0];
    if first.is_array() {
        let text = first[0].as_str().unwrap_or_default();
        (
            text.to_string(),
            first[1].as_str().unwrap_or(source).to_string(),
        )
    } else {
        let text = first.as_str().unwrap_or_default();
        (text.to_string(), source.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Canned(Vec<(&'static str, Result<&'static str, HttpErr>)>);

    impl Http for Canned {
        fn get(&self, url: &str) -> Result<Vec<u8>, HttpErr> {
            self.0
                .iter()
                .find(|(start, _)| url.starts_with(start))
                .map_or(
                    Err(HttpErr::Offline(format!("not canned: {url}"))),
                    |(_, said)| said.clone().map(|body| body.as_bytes().to_vec()),
                )
        }

        fn get_with_secret_header(&self, url: &str, _header: &str) -> Result<Vec<u8>, HttpErr> {
            Err(HttpErr::Broken(format!("{url}: sent no secret header")))
        }
    }

    #[test]
    fn translates_from_any_language() {
        let http = Canned(vec![(
            "https://translate.googleapis.com/translate_a/single?client=gtx&dt=t&sl=auto&tl=en&q=vida",
            Ok(r#"[[["life","vida",null,null,2]],null,"pt"]"#),
        )]);
        let rows = rows(&http, ":en vida");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "life");
        assert_eq!(rows[0].sub, "pt → en");
        assert_eq!(rows[0].act, Some(Act::copy("life")));
    }

    #[test]
    fn asks_the_other_client_when_rate_limited() {
        let http = Canned(vec![
            (
                "https://translate.googleapis.com/",
                Err(HttpErr::Status(TOO_MANY_REQUESTS)),
            ),
            (
                "https://clients5.google.com/translate_a/t?client=dict-chrome-ex&sl=en&tl=fr&q=good+morning",
                Ok(r#"["bonjour"]"#),
            ),
        ]);
        let rows = rows(&http, ":en>fr good morning");
        assert_eq!(rows[0].title, "bonjour");
        assert_eq!(rows[0].sub, "en → fr");
    }

    #[test]
    fn defines_a_word_and_says_when_it_has_none() {
        let http = Canned(vec![
            (
                "https://api.dictionaryapi.dev/api/v2/entries/en/run",
                Ok(
                    r#"[{"meanings":[{"partOfSpeech":"verb","definitions":[{"definition":"To move swiftly.","example":"Run!"}]}]}]"#,
                ),
            ),
            (
                "https://api.dictionaryapi.dev/api/v2/entries/en/vida",
                Err(HttpErr::Status(NOT_FOUND)),
            ),
        ]);
        let found = rows(&http, ":def run");
        assert_eq!(found[0].title, "To move swiftly.");
        assert_eq!(found[0].kind, "Verb");
        assert_eq!(found[0].sub, "Run!");
        assert_eq!(rows(&http, ":def vida")[0].title, "No definition found");
    }

    #[test]
    fn a_failure_is_a_note() {
        let found = rows(&Canned(vec![]), ":de hallo");
        assert!(found[0].is_note());
        assert_eq!(found[0].title, "Couldn't look that up");
    }

    #[test]
    fn shell_and_define_are_not_languages() {
        assert!(!prefixed(":sh ls"));
        assert!(prefixed(":def word"));
        assert!(!prefixed(":def"));
        assert!(prefixed(":zh-CN 你好"));
    }
}
