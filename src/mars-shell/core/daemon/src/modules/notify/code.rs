use std::sync::LazyLock;

use regex::Regex;

const SPLIT_HALF: usize = 3;
const SPLIT_LENGTH: usize = 2 * SPLIT_HALF + 1;
const SHORTEST_RUN: usize = 4;
const LONGEST_RUN: usize = 8;

static SAYS_IT_IS_A_CODE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(code|otp|passcode|password|verification|verify|2fa|pin|login|sign.?in|token)\b",
    )
    .expect("the pattern is valid")
});
static UNICODE_DIGIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\d$").expect("the pattern is valid"));

fn is_digit(c: char) -> bool {
    c.is_ascii_digit() || (!c.is_ascii() && UNICODE_DIGIT.is_match(c.encode_utf8(&mut [0; 4])))
}

fn may_not_touch_a_code(c: Option<&char>) -> bool {
    c.is_some_and(|&c| is_digit(c) || matches!(c, '.' | ',' | ':' | '/' | '-'))
}

#[must_use]
fn blank_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        match after.find('>') {
            Some(end) if end > 0 => {
                out.push(' ');
                rest = &after[end + 1..];
            }
            _ => {
                out.push('<');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[must_use]
pub(super) fn one_time_code(summary: &str, body: &str) -> Option<String> {
    let text = blank_tags(&format!("{summary} {body}"));
    if !SAYS_IT_IS_A_CODE.is_match(&text) {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
    (0..chars.len())
        .filter(|&start| start == 0 || !may_not_touch_a_code(chars.get(start - 1)))
        .find_map(|start| split_code_at(&chars, start).or_else(|| longest_code_at(&chars, start)))
}

fn split_code_at(chars: &[char], start: usize) -> Option<String> {
    let candidate = chars.get(start..start + SPLIT_LENGTH)?;
    let (first, rest) = candidate.split_at(SPLIT_HALF);
    let (separator, second) = rest.split_first()?;
    let is_code = first.iter().all(|&c| is_digit(c))
        && matches!(separator, ' ' | '-')
        && second.iter().all(|&c| is_digit(c))
        && !may_not_touch_a_code(chars.get(start + SPLIT_LENGTH));
    is_code.then(|| first.iter().chain(second).collect())
}

fn longest_code_at(chars: &[char], start: usize) -> Option<String> {
    let run = chars[start..]
        .iter()
        .take(LONGEST_RUN)
        .take_while(|&&c| is_digit(c))
        .count();
    (SHORTEST_RUN..=run)
        .rev()
        .find(|&length| !may_not_touch_a_code(chars.get(start + length)))
        .map(|length| chars[start..start + length].iter().collect())
}
