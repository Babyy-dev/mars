use num_bigint::BigInt;
use num_traits::Signed;

use super::num::Num;
use super::num::f64_to_int;
use super::num::log_of;

const DIGITS_MAX_BITS: u64 = 13_280;
const MAX_EXACT_FLOAT_INT: f64 = 1e15;
const MAX_GROUPED_CHARS: usize = 30;
const SHOWN_FLOAT_DIGITS: usize = 10;
const SMALLEST_PLAIN_EXPONENT: i64 = -4;

#[must_use]
pub(super) fn shown(value: &Num) -> (String, String) {
    match value {
        Num::Bool(b) => (
            u8::from(*b).to_string(),
            if *b { "True" } else { "False" }.into(),
        ),
        Num::Float(f) if f.fract() == 0.0 && f.abs() < MAX_EXACT_FLOAT_INT => {
            shown(&Num::Int(f64_to_int(*f)))
        }
        Num::Float(f) => {
            let plain = g(*f, SHOWN_FLOAT_DIGITS);
            let show = if plain.contains('e') {
                plain.clone()
            } else {
                group(&plain)
            };
            (show, plain)
        }
        Num::Int(i) => {
            if i.bits() > DIGITS_MAX_BITS {
                let plain = scientific(i);
                return (plain.clone(), plain);
            }
            let plain = i.to_string();
            let show = if plain.chars().count() <= MAX_GROUPED_CHARS {
                group(&plain)
            } else {
                plain.clone()
            };
            (show, plain)
        }
        Num::Complex(..) => (String::new(), String::new()),
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "the floor of a decimal exponent of an int in memory fits i64"
)]
fn scientific(i: &BigInt) -> String {
    let log = log_of(&Num::Int(i.abs()), f64::log10, 2f64.log10()).unwrap_or(0.0);
    let exponent = log.floor();
    let mantissa = 10f64.powf(log - exponent);
    let sign = if i.is_negative() { "-" } else { "" };
    format!(
        "{sign}{}e{}",
        g(mantissa, SHOWN_FLOAT_DIGITS),
        exponent as i64
    )
}

#[must_use]
pub(crate) fn g(x: f64, precision: usize) -> String {
    if x.is_nan() {
        return "nan".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf".into() } else { "-inf".into() };
    }
    if x == 0.0 {
        return if x.is_sign_negative() {
            "-0".into()
        } else {
            "0".into()
        };
    }
    let scientific = format!("{:.*e}", precision - 1, x);
    let (mantissa, exponent) = scientific
        .split_once('e')
        .expect("Rust's {:e} format always writes an exponent");
    let exponent: i64 = exponent
        .parse()
        .expect("Rust's {:e} exponent is a decimal int");
    let sign = if mantissa.starts_with('-') { "-" } else { "" };
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let fixed_below = i64::try_from(precision).unwrap_or(i64::MAX);
    if (SMALLEST_PLAIN_EXPONENT..fixed_below).contains(&exponent) {
        return format!("{sign}{}", fixed_notation(&digits, exponent));
    }
    let (first, rest) = digits.split_at(1);
    let rest = rest.trim_end_matches('0');
    let mantissa = if rest.is_empty() {
        first.to_string()
    } else {
        format!("{first}.{rest}")
    };
    let exponent_sign = if exponent < 0 { '-' } else { '+' };
    format!("{sign}{mantissa}e{exponent_sign}{:02}", exponent.abs())
}

fn fixed_notation(digits: &str, exponent: i64) -> String {
    let text = if let Ok(whole_digits_less_one) = usize::try_from(exponent) {
        let whole_digits = whole_digits_less_one + 1;
        let (whole, fraction) = digits.split_at(whole_digits.min(digits.len()));
        let padding = "0".repeat(whole_digits.saturating_sub(digits.len()));
        format!("{whole}{padding}.{fraction}")
    } else {
        let leading_zeros =
            usize::try_from(exponent.unsigned_abs() - 1).expect("a plain exponent is at least -4");
        format!("0.{}{digits}", "0".repeat(leading_zeros))
    };
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    }
}

#[must_use]
fn group(s: &str) -> String {
    let (sign, rest) = s.strip_prefix('-').map_or(("", s), |r| ("-", r));
    let (int, frac) = rest
        .split_once('.')
        .map_or((rest, None), |(i, f)| (i, Some(f)));
    let mut out = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    match frac {
        Some(f) => format!("{sign}{out}.{f}"),
        None => format!("{sign}{out}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g_is_pythons() {
        assert_eq!(g(1.0 / 3.0, 10), "0.3333333333");
        assert_eq!(g(1e16, 10), "1e+16");
        assert_eq!(g(123_456_789_012.5, 10), "1.23456789e+11");
        assert_eq!(g(0.000_123_4, 10), "0.0001234");
        assert_eq!(g(0.000_012_34, 10), "1.234e-05");
        assert_eq!(g(9.999_999_999_95, 10), "10");
        assert_eq!(group("-1234567.891"), "-1,234,567.891");
    }
}
