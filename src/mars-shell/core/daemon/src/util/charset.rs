use std::ops::RangeInclusive;
use std::str::FromStr;

use thiserror::Error;

const HEX: u32 = 16;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Charset {
    ranges: Vec<RangeInclusive<u32>>,
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("{0:?} isn't a code point or a range of them")]
pub(crate) struct ParseCharsetError(String);

impl Charset {
    #[must_use]
    pub(crate) fn covers(&self, scalar: char) -> bool {
        let code_point = u32::from(scalar);
        let first_reaching = self
            .ranges
            .partition_point(|range| *range.end() < code_point);
        self.ranges
            .get(first_reaching)
            .is_some_and(|range| range.contains(&code_point))
    }
}

fn code_point(hex: &str) -> Option<u32> {
    u32::from_str_radix(hex, HEX).ok()
}

fn code_point_range(token: &str) -> Result<RangeInclusive<u32>, ParseCharsetError> {
    let unreadable = || ParseCharsetError(token.to_string());
    let (start, end) = match token.split_once('-') {
        Some((start, end)) => (code_point(start), code_point(end)),
        None => (code_point(token), code_point(token)),
    };
    let (Some(start), Some(end)) = (start, end) else {
        return Err(unreadable());
    };
    if start > end {
        return Err(unreadable());
    }
    Ok(start..=end)
}

fn merged(mut ranges: Vec<RangeInclusive<u32>>) -> Vec<RangeInclusive<u32>> {
    ranges.sort_by_key(|range| *range.start());
    let mut merged: Vec<RangeInclusive<u32>> = Vec::with_capacity(ranges.len());
    for range in ranges {
        match merged.last_mut() {
            Some(last) if range.start().saturating_sub(1) <= *last.end() => {
                *last = *last.start()..=*last.end().max(range.end());
            }
            _ => merged.push(range),
        }
    }
    merged
}

impl FromStr for Charset {
    type Err = ParseCharsetError;

    fn from_str(text: &str) -> Result<Charset, ParseCharsetError> {
        let ranges = text
            .split_ascii_whitespace()
            .map(code_point_range)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Charset {
            ranges: merged(ranges),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fontconfig_charset_covers_its_points_and_ranges_only() {
        let charset: Charset = "23 2a 30-39 a9 200d 1f170-1f171 1f600".parse().unwrap();
        for covered in ['#', '*', '0', '5', '9', '©', '\u{200d}', '🅰', '🅱', '😀'] {
            assert!(charset.covers(covered), "{covered:?}");
        }
        for left_out in ['"', '$', '/', ':', 'A', '\u{200c}', '\u{1f16f}', '🅲', '😁'] {
            assert!(!charset.covers(left_out), "{left_out:?}");
        }
    }

    #[test]
    fn ranges_in_any_order_or_overlapping_cover_the_same() {
        let charset: Charset = "1f600 30-39 35-40 a9".parse().unwrap();
        assert_eq!(charset, "30-40 a9 1f600".parse::<Charset>().unwrap());
        assert!(charset.covers('@'));
        assert!(!charset.covers('A'));
    }

    #[test]
    fn an_unreadable_token_spoils_the_charset() {
        for (text, token) in [("23 zz 30", "zz"), ("23 39-30", "39-30"), ("23 30-", "30-")] {
            assert_eq!(
                text.parse::<Charset>(),
                Err(ParseCharsetError(token.to_string()))
            );
        }
    }

    #[test]
    fn no_ranges_cover_nothing() {
        let charset: Charset = "".parse().unwrap();
        assert!(!charset.covers('a'));
    }
}
