use std::io;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use thiserror::Error;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use super::picture::{Grey, Picture};
use super::resample::Filter;

pub(super) const LANGUAGES: &str = "eng";
const GIVE_UP_AFTER: Duration = Duration::from_mins(1);
const LIGHT_TEXT_BELOW: u8 = 128;
const SMALL_SIDE: usize = 1600;
const SMALL_UPSCALE: usize = 2;
const NOISE_BELOW: f64 = 30.0;
const WORD_LEVEL: &str = "5";
const TSV_COLUMNS: usize = 12;

#[derive(Debug, Error)]
pub(super) enum OcrError {
    #[error("OCR needs tesseract:  sudo pacman -S tesseract tesseract-data-eng")]
    Missing,
    #[error("OCR failed: {0}")]
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TextLine {
    pub block: i64,
    pub paragraph: i64,
    pub line: i64,
}

impl TextLine {
    fn same_paragraph(self, other: TextLine) -> bool {
        self.block == other.block && self.paragraph == other.paragraph
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Word {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub line: TextLine,
}

impl Word {
    #[must_use]
    pub(super) fn scaled_down(&self, scale: f64) -> Word {
        Word {
            text: self.text.clone(),
            x: self.x / scale,
            y: self.y / scale,
            w: self.w / scale,
            h: self.h / scale,
            line: self.line,
        }
    }

    pub(super) fn right(&self) -> f64 {
        self.x + self.w
    }

    pub(super) fn bottom(&self) -> f64 {
        self.y + self.h
    }

    pub(super) fn centre_x(&self) -> f64 {
        self.x + self.w / 2.0
    }

    pub(super) fn centre_y(&self) -> f64 {
        self.y + self.h / 2.0
    }
}

struct Prepared {
    pgm: Vec<u8>,
    factor: usize,
}

fn prepared(picture: &Picture) -> Prepared {
    let mut grey: Grey = picture.grey();
    if grey.median() < LIGHT_TEXT_BELOW {
        grey.invert();
    }
    let factor = if grey.width.max(grey.height) < SMALL_SIDE {
        SMALL_UPSCALE
    } else {
        1
    };
    if factor > 1 {
        grey = grey.resized(grey.width * factor, grey.height * factor, Filter::Lanczos);
    }
    Prepared {
        pgm: grey.to_pgm(),
        factor,
    }
}

fn word_of(row: &str, factor: f64) -> Option<Word> {
    let columns: Vec<&str> = row.split('\t').collect();
    if columns.len() < TSV_COLUMNS || columns[0] != WORD_LEVEL {
        return None;
    }
    let text = columns[11].trim();
    let confidence: f64 = columns[10].parse().ok()?;
    if text.is_empty() || confidence < NOISE_BELOW {
        return None;
    }
    let number = |i: usize| columns[i].parse::<f64>().ok();
    let int = |i: usize| columns[i].parse::<i64>().ok();
    Some(Word {
        text: text.to_string(),
        x: number(6)? / factor,
        y: number(7)? / factor,
        w: number(8)? / factor,
        h: number(9)? / factor,
        line: TextLine {
            block: int(2)?,
            paragraph: int(3)?,
            line: int(4)?,
        },
    })
}

#[must_use]
pub(super) fn words_of_tsv(tsv: &str, factor: f64) -> Vec<Word> {
    tsv.lines()
        .skip(1)
        .filter_map(|row| word_of(row, factor))
        .collect()
}

async fn tesseract(pgm: Vec<u8>) -> Result<String, OcrError> {
    let mut child = Command::new("tesseract")
        .args(["stdin", "stdout", "-l", LANGUAGES, "--psm", "3", "tsv"])
        .env("OMP_THREAD_LIMIT", "1")
        .env_remove("LD_PRELOAD")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => OcrError::Missing,
            _ => OcrError::Failed(e.to_string()),
        })?;
    let mut stdin = child.stdin.take();
    let feed = async move {
        if let Some(stdin) = &mut stdin {
            stdin.write_all(&pgm).await.ok();
        }
    };
    let finished = async { tokio::join!(feed, child.wait_with_output()).1 };
    let output = tokio::time::timeout(GIVE_UP_AFTER, finished)
        .await
        .map_err(|_| OcrError::Failed("tesseract took too long".into()))?
        .map_err(|e| OcrError::Failed(e.to_string()))?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(OcrError::Failed(if said.is_empty() {
            "tesseract failed".into()
        } else {
            said
        }));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub(super) async fn read(picture: Arc<Picture>) -> Result<Vec<Word>, OcrError> {
    let ready = tokio::task::spawn_blocking(move || prepared(&picture))
        .await
        .map_err(|e| OcrError::Failed(e.to_string()))?;
    let tsv = tesseract(ready.pgm).await?;
    Ok(words_of_tsv(&tsv, ready.factor as f64))
}

#[must_use]
pub(super) fn text_of(words: &[Word]) -> String {
    let mut out = String::new();
    let mut previous: Option<TextLine> = None;
    for word in words {
        match previous {
            None => {}
            Some(line) if line == word.line => out.push(' '),
            Some(line) if line.same_paragraph(word.line) => out.push('\n'),
            Some(_) => out.push_str("\n\n"),
        }
        out.push_str(&word.text);
        previous = Some(word.line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const TSV: &str = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext
1\t1\t0\t0\t0\t0\t0\t0\t800\t600\t-1\t
5\t1\t1\t1\t1\t1\t20\t40\t60\t20\t96.5\tHello
5\t1\t1\t1\t1\t2\t90\t40\t70\t20\t91\tworld
5\t1\t1\t1\t1\t3\t170\t40\t10\t20\t12\t|
5\t1\t1\t1\t2\t1\t20\t70\t60\t20\t95\tnext
5\t1\t2\t1\t1\t1\t20\t140\t60\t20\t95\tapart
5\t1\t2\t1\t1\t2\t90\t140\t60\t20\t95\t ";

    #[test]
    fn keeps_words_and_drops_noise() {
        let words = words_of_tsv(TSV, 2.0);
        let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(texts, ["Hello", "world", "next", "apart"]);
        assert!((words[0].x - 10.0).abs() < 1e-9);
        assert!((words[0].h - 10.0).abs() < 1e-9);
    }

    #[test]
    fn joins_lines_and_paragraphs() {
        let words = words_of_tsv(TSV, 1.0);
        assert_eq!(text_of(&words), "Hello world\nnext\n\napart");
    }
}
