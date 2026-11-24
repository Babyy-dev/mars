use std::io;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use thiserror::Error;
use tokio::process::Command;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

pub(super) const LANGUAGES: [(&str, &str); 7] = [
    ("en", "English"),
    ("hi", "Hindi"),
    ("mr", "Marathi"),
    ("de", "German"),
    ("fr", "French"),
    ("es", "Spanish"),
    ("ja", "Japanese"),
];
const GIVE_UP_AFTER: Duration = Duration::from_secs(25);
const RETRY_AFTER: Duration = Duration::from_millis(1500);
const SHIELD_OPEN: char = '\u{2045}';
const SHIELD_CLOSE: char = '\u{2046}';
const CHUNK_CHARS: usize = 1800;
const AT_ONCE: usize = 3;
const FLAGS: [&str; 20] = [
    "-no-ansi",
    "-no-autocorrect",
    "-show-original",
    "n",
    "-show-original-phonetics",
    "n",
    "-show-translation",
    "y",
    "-show-translation-phonetics",
    "n",
    "-show-prompt-message",
    "n",
    "-show-languages",
    "y",
    "-show-original-dictionary",
    "n",
    "-show-dictionary",
    "n",
    "-show-alternatives",
    "n",
];

static LANGUAGE_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\[ (.+) -> (.+) \]$").expect("the language line is valid"));
static ESCAPE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\\u\{([0-9a-fA-F]+)\}").expect("the escape is valid"));
static MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\[【［]\s*(\d+)\s*[\]】］]").expect("the marker is valid"));
static SHIELDED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\x{2045}\s*(\d+)\s*\x{2046}").expect("the shielded marker is valid")
});
static NOT_WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\W_]+").expect("the word pattern is valid"));

#[derive(Debug, Error)]
pub(super) enum TranslateError {
    #[error("needs translate-shell:  sudo pacman -S translate-shell")]
    Missing,
    #[error("translation took too long (offline?)")]
    TooSlow,
    #[error("{0}")]
    Failed(String),
}

pub(super) struct Translations {
    pub texts: Vec<Option<String>>,
    pub failure: Option<TranslateError>,
}

#[derive(Debug, PartialEq)]
pub(super) struct Translation {
    pub text: String,
    pub source: String,
    pub target: String,
    pub same_language: bool,
}

fn decoded(name: &str) -> String {
    ESCAPE
        .replace_all(name, |found: &regex::Captures| {
            u32::from_str_radix(&found[1], 16)
                .ok()
                .and_then(char::from_u32)
                .map(String::from)
                .unwrap_or_default()
        })
        .into_owned()
}

#[must_use]
pub(super) fn translation_of(output: &str) -> Translation {
    let lines: Vec<&str> = output.split('\n').collect();
    let last = lines.last().copied().unwrap_or_default();
    let Some(found) = LANGUAGE_LINE.captures(last) else {
        return Translation {
            text: output.to_string(),
            source: String::new(),
            target: String::new(),
            same_language: true,
        };
    };
    let (source, target) = (decoded(&found[1]), decoded(&found[2]));
    Translation {
        text: lines[..lines.len() - 1]
            .join("\n")
            .trim_end_matches('\n')
            .to_string(),
        same_language: source == target,
        source,
        target,
    }
}

pub(super) async fn translate(text: &str, target: &str) -> Result<Translation, TranslateError> {
    let run = Command::new("trans")
        .args(FLAGS)
        .arg(format!(":{target}"))
        .arg("--")
        .arg(text)
        .env_remove("LD_PRELOAD")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(GIVE_UP_AFTER, run)
        .await
        .map_err(|_| TranslateError::TooSlow)?
        .map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => TranslateError::Missing,
            _ => TranslateError::Failed(e.to_string()),
        })?;
    let said = String::from_utf8_lossy(&output.stdout);
    let said = said.trim_end_matches('\n');
    if !output.status.success() || said.is_empty() {
        let complaint = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(TranslateError::Failed(if complaint.is_empty() {
            "translation failed (offline?)".into()
        } else {
            complaint
        }));
    }
    Ok(translation_of(said))
}

#[must_use]
pub(super) fn packed(texts: &[String]) -> Vec<String> {
    let mut chunks: Vec<String> = Vec::new();
    let mut current: Vec<String> = Vec::new();
    let mut size = 0;
    for (i, text) in texts.iter().enumerate() {
        let words: Vec<&str> = text.split_whitespace().collect();
        let piece = format!("[{}] {}", i + 1, shielded(&words.join(" ")));
        if !current.is_empty() && size + piece.chars().count() > CHUNK_CHARS {
            chunks.push(current.join(" "));
            current.clear();
            size = 0;
        }
        size += piece.chars().count() + 1;
        current.push(piece);
    }
    if !current.is_empty() {
        chunks.push(current.join(" "));
    }
    chunks
}

fn shielded(text: &str) -> String {
    MARKER
        .replace_all(text, |found: &regex::Captures| {
            format!("{SHIELD_OPEN}{}{SHIELD_CLOSE}", &found[1])
        })
        .into_owned()
}

fn unshielded(text: &str) -> String {
    SHIELDED.replace_all(text, "[$1]").into_owned()
}

pub(super) fn unpack(translated: &str, into: &mut [Option<String>]) {
    let mut marks = MARKER.captures_iter(translated).peekable();
    while let Some(mark) = marks.next() {
        let whole = mark.get(0).expect("a match has its whole text");
        let end = marks
            .peek()
            .and_then(|next| next.get(0))
            .map_or(translated.len(), |next| next.start());
        let body = translated[whole.end()..end].trim();
        let Some(slot) = mark[1]
            .parse::<usize>()
            .ok()
            .and_then(|n| n.checked_sub(1))
            .and_then(|i| into.get_mut(i))
        else {
            continue;
        };
        if !body.is_empty() {
            *slot = Some(unshielded(body));
        }
    }
}

async fn translate_with_one_retry(
    chunk: &str,
    target: &str,
) -> Result<Translation, TranslateError> {
    match translate(chunk, target).await {
        Err(TranslateError::Failed(_)) => {
            tokio::time::sleep(RETRY_AFTER).await;
            translate(chunk, target).await
        }
        answer => answer,
    }
}

pub(super) async fn translate_many(
    texts: &[String],
    target: &str,
) -> Result<Translations, TranslateError> {
    let turns = Arc::new(Semaphore::new(AT_ONCE));
    let mut running = JoinSet::new();
    let chunks = packed(texts);
    let chunk_count = chunks.len();
    for chunk in chunks {
        let (turns, target) = (Arc::clone(&turns), target.to_string());
        running.spawn(async move {
            let _turn = turns.acquire_owned().await;
            translate_with_one_retry(&chunk, &target).await
        });
    }
    let mut out = vec![None; texts.len()];
    let mut failures = Vec::new();
    while let Some(finished) = running.join_next().await {
        match finished.map_err(|e| TranslateError::Failed(e.to_string())) {
            Ok(Ok(translated)) => unpack(&translated.text, &mut out),
            Ok(Err(error)) | Err(error) => failures.push(error),
        }
    }
    if failures.len() == chunk_count {
        return Err(failures.pop().expect("at least one chunk was sent"));
    }
    Ok(Translations {
        texts: out,
        failure: failures.pop(),
    })
}

#[must_use]
pub(super) fn same_text(a: &str, b: &str) -> bool {
    let plain = |t: &str| NOT_WORD.replace_all(&t.to_lowercase(), "").into_owned();
    plain(a) == plain(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_languages_line() {
        let found = translation_of("Bonjour\nle monde\n[ English -> Fran\\u{e7}ais ]");
        assert_eq!(found.text, "Bonjour\nle monde");
        assert_eq!(found.target, "Français");
        assert!(!found.same_language);
        assert!(translation_of("Hello").same_language);
    }

    #[test]
    fn packs_and_unpacks_by_marker() {
        let texts = vec!["one  two".to_string(), "three".to_string()];
        assert_eq!(packed(&texts), ["[1] one two [2] three"]);
        let mut out = vec![None, None];
        unpack("【1】 eins zwei [ 2 ] drei", &mut out);
        assert_eq!(out, [Some("eins zwei".into()), Some("drei".into())]);
    }

    #[test]
    fn brackets_in_the_text_stay_in_their_paragraph() {
        let texts = vec!["the capital[2] of France".to_string(), "next".to_string()];
        let chunk = &packed(&texts)[0];
        assert_eq!(chunk.matches('[').count(), 2);
        let mut out = vec![None, None];
        unpack(&chunk.replace("capital", "Hauptstadt"), &mut out);
        assert_eq!(
            out,
            [
                Some("the Hauptstadt[2] of France".into()),
                Some("next".into())
            ]
        );
    }

    #[test]
    fn same_text_ignores_case_and_marks() {
        assert!(same_text("Hello, World!", "hello world"));
        assert!(!same_text("Hello", "Hallo"));
    }
}
