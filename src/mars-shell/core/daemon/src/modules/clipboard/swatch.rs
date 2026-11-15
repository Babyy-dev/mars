const NONE_PARSED: &str = "#00000000";
const OPAQUE: u8 = u8::MAX;
const CHANNEL_MAX: f64 = 255.0;
const PERCENT: f64 = 100.0;

#[derive(Debug, PartialEq)]
struct Rgba {
    red: u8,
    green: u8,
    blue: u8,
    alpha: u8,
}

#[must_use]
pub(super) fn swatch(css: &str) -> String {
    let Some(colour) = hex(css).or_else(|| functional(css)) else {
        return NONE_PARSED.into();
    };
    let Rgba {
        red,
        green,
        blue,
        alpha,
    } = colour;
    if alpha == OPAQUE {
        format!("#{red:02x}{green:02x}{blue:02x}")
    } else {
        format!("#{alpha:02x}{red:02x}{green:02x}{blue:02x}")
    }
}

fn hex(css: &str) -> Option<Rgba> {
    let digits = css.strip_prefix('#')?;
    if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let doubled: String;
    let digits = if digits.len() == 3 {
        doubled = digits.chars().flat_map(|c| [c, c]).collect();
        doubled.as_str()
    } else {
        digits
    };
    let channel = |at: usize| u8::from_str_radix(digits.get(at..at + 2)?, 16).ok();
    match digits.len() {
        6 | 8 => Some(Rgba {
            red: channel(0)?,
            green: channel(2)?,
            blue: channel(4)?,
            alpha: if digits.len() == 8 {
                channel(6)?
            } else {
                OPAQUE
            },
        }),
        _ => None,
    }
}

fn functional(css: &str) -> Option<Rgba> {
    let (inner, with_alpha) = match css.strip_prefix("rgba(") {
        Some(rest) => (rest, true),
        None => (css.strip_prefix("rgb(")?, false),
    };
    let parts: Vec<&str> = inner.strip_suffix(')')?.split(',').collect();
    let wanted = if with_alpha { 4 } else { 3 };
    if parts.len() != wanted {
        return None;
    }
    Some(Rgba {
        red: channel(parts[0])?,
        green: channel(parts[1])?,
        blue: channel(parts[2])?,
        alpha: if with_alpha { alpha(parts[3])? } else { OPAQUE },
    })
}

fn channel(part: &str) -> Option<u8> {
    let part = part.trim();
    let value = match part.strip_suffix('%') {
        Some(percent) => number(percent)? / PERCENT * CHANNEL_MAX,
        None => number(part)?,
    };
    Some(rounded_byte(value))
}

fn alpha(part: &str) -> Option<u8> {
    Some(rounded_byte(
        number(part.trim())?.clamp(0.0, 1.0) * CHANNEL_MAX,
    ))
}

fn number(text: &str) -> Option<f64> {
    text.parse::<f64>().ok().filter(|value| value.is_finite())
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=255 first, so the rounded value fits a byte"
)]
fn rounded_byte(value: f64) -> u8 {
    value.clamp(0.0, CHANNEL_MAX).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_gdk_reads_and_nothing_else() {
        for (css, wanted) in [
            ("#abc", "#aabbcc"),
            ("#AABBCC", "#aabbcc"),
            ("#aabbcc80", "#80aabbcc"),
            ("rgb(10,20,30)", "#0a141e"),
            ("rgb( 10, 20 ,30 )", "#0a141e"),
            ("rgba(10, 20, 30, .5)", "#800a141e"),
            ("rgb(10%,20,30%)", "#1a144d"),
            ("rgb(300,-5,1e1)", "#ff000a"),
            ("rgba(10,20,30,2)", "#0a141e"),
            ("rgba(10, 20, 30, 50%)", NONE_PARSED),
            ("rgb(10,20,30,0.5)", NONE_PARSED),
            ("rgba(10,20,30)", NONE_PARSED),
            ("rgb(10 20 30)", NONE_PARSED),
            (" #abc", NONE_PARSED),
            ("#abcd", NONE_PARSED),
        ] {
            assert_eq!(swatch(css), wanted, "{css}");
        }
    }
}
