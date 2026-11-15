use serde_json::{Value, json};

use super::ocr::Word;

const NEXT_ROW_PAST: f64 = 0.5;
const SAME_ROW_WITHIN: f64 = 0.6;
const SIDEWAYS_COST: f64 = 3.0;
const COLUMN_GAP: f64 = 2.5;

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Up,
    Down,
}

impl Way {
    fn sign(self) -> f64 {
        match self {
            Way::Up => -1.0,
            Way::Down => 1.0,
        }
    }
}

fn first_lowest<I: Iterator<Item = (usize, f64)>>(scored: I) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (index, score) in scored {
        if best.is_none_or(|(_, lowest)| score < lowest) {
            best = Some((index, score));
        }
    }
    best.map(|(index, _)| index)
}

fn row_neighbour(words: &[Word], from: usize, way: Way) -> usize {
    let current = &words[from];
    let (cx, cy) = (current.centre_x(), current.centre_y());
    let ahead: Vec<usize> = (0..words.len())
        .filter(|&k| (words[k].centre_y() - cy) * way.sign() > current.h * NEXT_ROW_PAST)
        .collect();
    let same_block: Vec<usize> = ahead
        .iter()
        .copied()
        .filter(|&k| words[k].line.block == current.line.block)
        .collect();
    let rise = |k: usize| (words[k].centre_y() - cy).abs();
    if let Some(gap) = same_block.iter().map(|&k| rise(k)).reduce(f64::min) {
        let row = same_block
            .iter()
            .copied()
            .filter(|&k| rise(k) - gap < current.h * SAME_ROW_WITHIN);
        return first_lowest(row.map(|k| (k, (words[k].centre_x() - cx).abs()))).unwrap_or(from);
    }
    let cost = |k: usize| {
        let word = &words[k];
        let sideways = (word.x - cx).max(0.0).max(cx - word.right());
        rise(k) + SIDEWAYS_COST * sideways
    };
    first_lowest(ahead.into_iter().map(|k| (k, cost(k)))).unwrap_or(from)
}

fn line_ends(words: &[Word], at: usize) -> (usize, usize) {
    let line = words[at].line;
    let first = words.iter().position(|w| w.line == line).unwrap_or(at);
    let last = words.iter().rposition(|w| w.line == line).unwrap_or(at);
    (first, last)
}

fn joins_previous(words: &[Word], at: usize) -> bool {
    let Some(previous) = at.checked_sub(1).map(|p| &words[p]) else {
        return false;
    };
    let word = &words[at];
    let gap = word.x - previous.right();
    word.line == previous.line && gap <= COLUMN_GAP * word.h.max(previous.h) && gap >= -word.h
}

#[must_use]
pub(super) fn screen_words(words: &[Word]) -> Vec<Value> {
    (0..words.len())
        .map(|i| {
            let word = &words[i];
            let (home, end) = line_ends(words, i);
            json!({
                "x": word.x, "y": word.y, "w": word.w, "h": word.h,
                "up": row_neighbour(words, i, Way::Up),
                "down": row_neighbour(words, i, Way::Down),
                "home": home,
                "end": end,
                "joins": joins_previous(words, i),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::ocr::TextLine;
    use super::*;

    fn word(x: f64, y: f64, block: i64, line: i64) -> Word {
        Word {
            text: "w".into(),
            x,
            y,
            w: 40.0,
            h: 10.0,
            line: TextLine {
                block,
                paragraph: 1,
                line,
            },
        }
    }

    #[test]
    fn down_stays_in_its_block_and_column() {
        let words = [
            word(0.0, 0.0, 1, 1),
            word(50.0, 0.0, 1, 1),
            word(300.0, 5.0, 2, 1),
            word(300.0, 20.0, 2, 2),
            word(0.0, 20.0, 1, 2),
            word(50.0, 20.0, 1, 2),
        ];
        assert_eq!(row_neighbour(&words, 1, Way::Down), 5);
        assert_eq!(row_neighbour(&words, 5, Way::Up), 1);
        assert_eq!(row_neighbour(&words, 0, Way::Up), 0);
        assert_eq!(line_ends(&words, 5), (4, 5));
    }

    #[test]
    fn a_wide_gap_starts_a_new_highlight() {
        let words = [
            word(0.0, 0.0, 1, 1),
            word(50.0, 0.0, 1, 1),
            word(200.0, 0.0, 1, 1),
        ];
        assert!(!joins_previous(&words, 0));
        assert!(joins_previous(&words, 1));
        assert!(!joins_previous(&words, 2));
    }
}
