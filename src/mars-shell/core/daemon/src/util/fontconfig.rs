use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::process::Stdio;
use std::str::FromStr;

use thiserror::Error;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

use super::charset::Charset;
use super::charset::ParseCharsetError;

const SFNT_MAGICS: [[u8; 4]; 3] = [[0x00, 0x01, 0x00, 0x00], *b"OTTO", *b"true"];
const FC_SCAN: &str = "fc-scan";
const FC_CACHE: &str = "fc-cache";
const FC_MATCH: &str = "fc-match";
const RESCAN_EVEN_IF_CACHED: &str = "--force";
const FIRST_FAMILY_PER_FACE: &str = "%{family[0]}\n";
const LANGUAGES_THEN_CHARACTERS_DRAWN: &str = "%{lang}\n%{charset}";
const LANGUAGE_SEPARATOR: char = '|';

#[derive(Debug, Error)]
pub(crate) enum CacheError {
    #[error("fc-cache: {0}")]
    NotStarted(io::Error),
    #[error("fc-cache {}: {said}", folder.display())]
    Failed { folder: PathBuf, said: String },
}

#[derive(Debug, Error)]
pub(crate) enum ResolveError {
    #[error("fc-match: {0}")]
    NotStarted(io::Error),
    #[error("fc-match {family}: {said}")]
    Failed { family: String, said: String },
    #[error("fc-match {family}: {source}")]
    Unreadable {
        family: String,
        source: ParseFaceError,
    },
}

#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum ParseFaceError {
    #[error("no charset line after the languages")]
    NoCharsetLine,
    #[error(transparent)]
    Charset(#[from] ParseCharsetError),
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ResolvedFace {
    languages: Vec<String>,
    pub(crate) charset: Charset,
}

impl ResolvedFace {
    #[must_use]
    pub(crate) fn has_language(&self, tag: &str) -> bool {
        self.languages.iter().any(|language| language == tag)
    }
}

impl FromStr for ResolvedFace {
    type Err = ParseFaceError;

    fn from_str(printed: &str) -> Result<ResolvedFace, ParseFaceError> {
        let (languages, charset) = printed
            .split_once('\n')
            .ok_or(ParseFaceError::NoCharsetLine)?;
        Ok(ResolvedFace {
            languages: languages
                .split(LANGUAGE_SEPARATOR)
                .map(str::trim)
                .filter(|language| !language.is_empty())
                .map(String::from)
                .collect(),
            charset: charset.parse()?,
        })
    }
}

async fn has_sfnt_header(file: &Path) -> bool {
    let mut header = [0_u8; 4];
    let Ok(mut opened) = tokio::fs::File::open(file).await else {
        return false;
    };
    opened.read_exact(&mut header).await.is_ok() && SFNT_MAGICS.contains(&header)
}

pub(crate) async fn font_family(file: &Path) -> Option<String> {
    if !has_sfnt_header(file).await {
        return None;
    }
    let scanned = Command::new(FC_SCAN)
        .arg("--format")
        .arg(FIRST_FAMILY_PER_FACE)
        .arg(file)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .ok()?;
    if !scanned.status.success() {
        return None;
    }
    String::from_utf8_lossy(&scanned.stdout)
        .lines()
        .map(str::trim)
        .find(|family| !family.is_empty())
        .map(String::from)
}

pub(crate) async fn cache_refreshed(folder: &Path) -> Result<(), CacheError> {
    let refreshed = Command::new(FC_CACHE)
        .arg(RESCAN_EVEN_IF_CACHED)
        .arg(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(CacheError::NotStarted)?;
    if refreshed.status.success() {
        return Ok(());
    }
    Err(CacheError::Failed {
        folder: folder.to_path_buf(),
        said: String::from_utf8_lossy(&refreshed.stderr)
            .trim()
            .to_string(),
    })
}

pub(crate) async fn resolved_face(family: &str) -> Result<ResolvedFace, ResolveError> {
    let matched = Command::new(FC_MATCH)
        .arg("--format")
        .arg(LANGUAGES_THEN_CHARACTERS_DRAWN)
        .arg(family)
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(ResolveError::NotStarted)?;
    if !matched.status.success() {
        return Err(ResolveError::Failed {
            family: family.to_string(),
            said: String::from_utf8_lossy(&matched.stderr).trim().to_string(),
        });
    }
    String::from_utf8_lossy(&matched.stdout)
        .parse()
        .map_err(|source| ResolveError::Unreadable {
            family: family.to_string(),
            source,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resolved_face_has_its_languages_and_charset() {
        let face: ResolvedFace = "aa|ab|und-zsye\n23 30-39 1f600".parse().unwrap();
        assert_eq!(face.languages, ["aa", "ab", "und-zsye"]);
        assert!(face.has_language("und-zsye"));
        assert!(!face.has_language("und"));
        assert!(face.charset.covers('😀'));
        assert!(!face.charset.covers('A'));
    }

    #[test]
    fn a_face_with_no_languages_has_none() {
        let face: ResolvedFace = "\n41-5a".parse().unwrap();
        assert!(face.languages.is_empty());
        assert!(face.charset.covers('A'));
    }

    #[test]
    fn an_answer_without_a_charset_line_or_with_a_bad_charset_is_unreadable() {
        assert_eq!(
            "aa|ab".parse::<ResolvedFace>(),
            Err(ParseFaceError::NoCharsetLine)
        );
        assert!(matches!(
            "aa\n23 zz".parse::<ResolvedFace>(),
            Err(ParseFaceError::Charset(_))
        ));
    }
}
