use std::cmp::Ordering;

use super::row::Row;
use super::text::WORD;
use super::things::FILLER;

const ASKED_WEIGHT: f64 = 1.05;
const UNASKED_MAX: usize = 3;
const WORD_OR_BETTER: f64 = WORD * 0.95;
const MIN_UNASKED_LETTERS: usize = 3;

pub(super) struct Asking {
    pub asked: bool,
    pub terms: Vec<String>,
}

impl Asking {
    #[must_use]
    pub(super) fn read(words: &[String], ask: &[&str], skipped: &[&str]) -> Asking {
        let asked = words.iter().any(|word| ask.contains(&word.as_str()));
        let terms = words
            .iter()
            .filter(|word| {
                let word = word.as_str();
                !ask.contains(&word) && !skipped.contains(&word) && !FILLER.contains(&word)
            })
            .cloned()
            .collect();
        Asking { asked, terms }
    }

    #[must_use]
    pub(super) fn too_short(&self) -> bool {
        let letters: usize = self.terms.iter().map(|term| term.chars().count()).sum();
        !self.asked && letters < MIN_UNASKED_LETTERS
    }

    #[must_use]
    pub(super) fn weighed(&self, score: f64, unasked_weight: f64) -> Option<f64> {
        if self.asked {
            Some(score * ASKED_WEIGHT)
        } else {
            (score >= WORD_OR_BETTER).then_some(score * unasked_weight)
        }
    }

    pub(super) fn keep_best(&self, rows: &mut Vec<Row>) {
        rows.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(Ordering::Equal));
        if !self.asked {
            rows.truncate(UNASKED_MAX);
        }
    }
}
