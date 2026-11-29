use std::cmp::Ordering;

const DEFAULT_EPOCH: &[u8] = b"0";

struct FullVersion<'v> {
    epoch: &'v [u8],
    version: &'v [u8],
    release: Option<&'v [u8]>,
}

impl<'v> FullVersion<'v> {
    fn split(full: &'v [u8]) -> FullVersion<'v> {
        let epoch_digits = full.iter().take_while(|byte| byte.is_ascii_digit()).count();
        let release_dash = full[epoch_digits..]
            .iter()
            .rposition(|&byte| byte == b'-')
            .map(|dash| dash + epoch_digits);
        let (epoch, version_start) = if full.get(epoch_digits) == Some(&b':') {
            let epoch = &full[..epoch_digits];
            let epoch = if epoch.is_empty() {
                DEFAULT_EPOCH
            } else {
                epoch
            };
            (epoch, epoch_digits + 1)
        } else {
            (DEFAULT_EPOCH, 0)
        };
        match release_dash {
            Some(dash) => FullVersion {
                epoch,
                version: &full[version_start..dash],
                release: Some(&full[dash + 1..]),
            },
            None => FullVersion {
                epoch,
                version: &full[version_start..],
                release: None,
            },
        }
    }
}

#[must_use]
pub(crate) fn vercmp(left: &str, right: &str) -> Ordering {
    if left == right {
        return Ordering::Equal;
    }
    let left = FullVersion::split(left.as_bytes());
    let right = FullVersion::split(right.as_bytes());
    compare_segments(left.epoch, right.epoch)
        .then_with(|| compare_segments(left.version, right.version))
        .then_with(|| match (left.release, right.release) {
            (Some(left), Some(right)) => compare_segments(left, right),
            _ => Ordering::Equal,
        })
}

fn compare_segments(left: &[u8], right: &[u8]) -> Ordering {
    if left == right {
        return Ordering::Equal;
    }
    let mut left_at = 0;
    let mut right_at = 0;
    let mut left_segment_end = 0;
    let mut right_segment_end = 0;
    while left_at < left.len() && right_at < right.len() {
        left_at = run_end(left, left_at, |byte| !byte.is_ascii_alphanumeric());
        right_at = run_end(right, right_at, |byte| !byte.is_ascii_alphanumeric());
        if left_at == left.len() || right_at == right.len() {
            break;
        }
        let left_separator = left_at - left_segment_end;
        let right_separator = right_at - right_segment_end;
        if left_separator != right_separator {
            return left_separator.cmp(&right_separator);
        }
        let numeric = left[left_at].is_ascii_digit();
        let same_kind: fn(&u8) -> bool = if numeric {
            u8::is_ascii_digit
        } else {
            u8::is_ascii_alphabetic
        };
        left_segment_end = run_end(left, left_at, same_kind);
        right_segment_end = run_end(right, right_at, same_kind);
        if right_segment_end == right_at {
            return if numeric {
                Ordering::Greater
            } else {
                Ordering::Less
            };
        }
        let left_segment = &left[left_at..left_segment_end];
        let right_segment = &right[right_at..right_segment_end];
        let order = if numeric {
            compare_numbers(left_segment, right_segment)
        } else {
            left_segment.cmp(right_segment)
        };
        if order != Ordering::Equal {
            return order;
        }
        left_at = left_segment_end;
        right_at = right_segment_end;
    }
    compare_leftovers(&left[left_at..], &right[right_at..])
}

fn compare_numbers(left: &[u8], right: &[u8]) -> Ordering {
    let left = trim_leading_zeros(left);
    let right = trim_leading_zeros(right);
    left.len().cmp(&right.len()).then_with(|| left.cmp(right))
}

fn compare_leftovers(left: &[u8], right: &[u8]) -> Ordering {
    match (left.first(), right.first()) {
        (None, None) => Ordering::Equal,
        (None, Some(right_first)) if !right_first.is_ascii_alphabetic() => Ordering::Less,
        (Some(left_first), _) if left_first.is_ascii_alphabetic() => Ordering::Less,
        _ => Ordering::Greater,
    }
}

fn trim_leading_zeros(digits: &[u8]) -> &[u8] {
    let zeros = digits.iter().take_while(|&&digit| digit == b'0').count();
    &digits[zeros..]
}

fn run_end(text: &[u8], from: usize, keep_going: fn(&u8) -> bool) -> usize {
    text[from..]
        .iter()
        .position(|byte| !keep_going(byte))
        .map_or(text.len(), |offset| from + offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PACMAN_VERCMP_CASES: &[(&str, &str, Ordering)] = &[
        ("1.5.0", "1.5.0", Ordering::Equal),
        ("1.5.1", "1.5.0", Ordering::Greater),
        ("1.5.1", "1.5", Ordering::Greater),
        ("1.5.0-1", "1.5.0-1", Ordering::Equal),
        ("1.5.0-1", "1.5.0-2", Ordering::Less),
        ("1.5.0-1", "1.5.1-1", Ordering::Less),
        ("1.5.0-2", "1.5.1-1", Ordering::Less),
        ("1.5-1", "1.5.1-1", Ordering::Less),
        ("1.5-2", "1.5.1-1", Ordering::Less),
        ("1.5-2", "1.5.1-2", Ordering::Less),
        ("1.5", "1.5-1", Ordering::Equal),
        ("1.5-1", "1.5", Ordering::Equal),
        ("1.1-1", "1.1", Ordering::Equal),
        ("1.0-1", "1.1", Ordering::Less),
        ("1.1-1", "1.0", Ordering::Greater),
        ("1.5b-1", "1.5-1", Ordering::Less),
        ("1.5b", "1.5", Ordering::Less),
        ("1.5b-1", "1.5", Ordering::Less),
        ("1.5b", "1.5.1", Ordering::Less),
        ("1.0a", "1.0alpha", Ordering::Less),
        ("1.0alpha", "1.0b", Ordering::Less),
        ("1.0b", "1.0beta", Ordering::Less),
        ("1.0beta", "1.0rc", Ordering::Less),
        ("1.0rc", "1.0", Ordering::Less),
        ("1.5.a", "1.5", Ordering::Greater),
        ("1.5.b", "1.5.a", Ordering::Greater),
        ("1.5.1", "1.5.b", Ordering::Greater),
        ("1.5.b-1", "1.5.b", Ordering::Equal),
        ("1.5-1", "1.5.b", Ordering::Less),
        ("2.0", "2_0", Ordering::Equal),
        ("2.0_a", "2_0.a", Ordering::Equal),
        ("2.0a", "2.0.a", Ordering::Less),
        ("2___a", "2_a", Ordering::Greater),
        ("0:1.0", "0:1.0", Ordering::Equal),
        ("0:1.0", "0:1.1", Ordering::Less),
        ("1:1.0", "0:1.0", Ordering::Greater),
        ("1:1.0", "0:1.1", Ordering::Greater),
        ("1:1.0", "2:1.1", Ordering::Less),
        ("1:1.0", "0:1.0-1", Ordering::Greater),
        ("1:1.0-1", "0:1.1-1", Ordering::Greater),
        ("0:1.0", "1.0", Ordering::Equal),
        ("0:1.0", "1.1", Ordering::Less),
        ("0:1.1", "1.0", Ordering::Greater),
        ("1:1.0", "1.0", Ordering::Greater),
        ("1:1.0", "1.1", Ordering::Greater),
        ("1:1.1", "1.1", Ordering::Greater),
    ];

    #[test]
    fn matches_pacman_vercmp_table_both_ways() {
        for &(left, right, expected) in PACMAN_VERCMP_CASES {
            assert_eq!(vercmp(left, right), expected, "vercmp {left} {right}");
            assert_eq!(
                vercmp(right, left),
                expected.reverse(),
                "vercmp {right} {left}"
            );
        }
    }

    #[test]
    fn long_numbers_compare_by_digits_not_overflow() {
        assert_eq!(
            vercmp("20261019.123456789012345678901", "20261019.99"),
            Ordering::Greater
        );
        assert_eq!(vercmp("1.007", "1.7"), Ordering::Equal);
    }

    #[test]
    fn real_arch_versions_order_as_pacman_does() {
        assert_eq!(vercmp("7.1.0.r9.g54d9411-4", "7.1.0-1"), Ordering::Greater);
        assert_eq!(vercmp("1:2.44-1", "2.45-1"), Ordering::Greater);
        assert_eq!(vercmp("26.06-1", "26.06-2"), Ordering::Less);
    }
}
