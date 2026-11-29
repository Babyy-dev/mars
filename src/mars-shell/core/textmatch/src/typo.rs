use std::array;
use std::mem;

const LONGEST_FORGIVEN_WORD: usize = 32;
const SHORTEST_WITH_ONE_TYPO: usize = 4;
const SHORTEST_WITH_TWO_TYPOS: usize = 8;

type Row = [usize; LONGEST_FORGIVEN_WORD + 1];

pub(crate) fn near_a_word(typed: &str, words: &[String]) -> bool {
    let mut letters = ['\0'; LONGEST_FORGIVEN_WORD];
    let mut count = 0;
    for c in typed.chars() {
        let Some(slot) = letters.get_mut(count) else {
            return false;
        };
        *slot = c;
        count += 1;
    }
    let allowed = typos_allowed(count);
    allowed > 0
        && words
            .iter()
            .any(|word| begins_within(&letters[..count], word, allowed))
}

fn typos_allowed(letters: usize) -> usize {
    if letters < SHORTEST_WITH_ONE_TYPO {
        0
    } else if letters < SHORTEST_WITH_TWO_TYPOS {
        1
    } else {
        2
    }
}

fn begins_within(typed: &[char], word: &str, allowed: usize) -> bool {
    if word.chars().next() != typed.first().copied() {
        return false;
    }
    let mut before_previous: Row = [0; LONGEST_FORGIVEN_WORD + 1];
    let mut previous: Row = array::from_fn(|column| column);
    let mut current: Row = [0; LONGEST_FORGIVEN_WORD + 1];
    let mut previous_letter = None;
    for (row, letter) in (1..).zip(word.chars()) {
        current[0] = row;
        let mut row_least = row;
        for (at, &typed_letter) in typed.iter().enumerate() {
            let column = at + 1;
            let replaced = previous[at] + usize::from(typed_letter != letter);
            let mut least = replaced.min(previous[column] + 1).min(current[at] + 1);
            let swapped =
                at > 0 && previous_letter == Some(typed_letter) && typed[at - 1] == letter;
            if swapped {
                least = least.min(before_previous[at - 1] + 1);
            }
            current[column] = least;
            row_least = row_least.min(least);
        }
        if current[typed.len()] <= allowed {
            return true;
        }
        if row_least > allowed {
            return false;
        }
        mem::swap(&mut before_previous, &mut previous);
        mem::swap(&mut previous, &mut current);
        previous_letter = Some(letter);
    }
    false
}
