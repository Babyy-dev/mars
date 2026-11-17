use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use serde_json::{Value, json};

const FALLBACK: &str = "@define-color bg #2E3440; @define-color fg #D8DEE9; @define-color accent #88C0D0;\
@define-color green #A3BE8C; @define-color red #BF616A; @define-color yellow #EBCB8B;";
const DARK_BELOW: f64 = 0.5;

#[must_use]
pub(super) fn file_mtime(file: &Path) -> i64 {
    fs::metadata(file)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| {
            i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
        })
}

#[must_use]
pub(super) fn colors_state(text: &str, mtime: i64) -> Value {
    let colors = parse(&format!("{FALLBACK}{text}"));
    let dark = colors
        .get("bg")
        .and_then(|bg| rgb(bg))
        .is_none_or(|background| luminance(background) < DARK_BELOW);
    json!({"mtime": mtime, "dark": dark, "colors": colors})
}

#[must_use]
fn parse(text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for part in text.split([';', '\n']) {
        let words: Vec<&str> = part.split_whitespace().collect();
        if let ["@define-color", name, value @ ..] = words.as_slice()
            && !value.is_empty()
        {
            out.insert(name.to_string(), value.join(" "));
        }
    }
    out
}

#[derive(Clone, Copy)]
struct Rgb {
    red: f64,
    green: f64,
    blue: f64,
}

fn luminance(color: Rgb) -> f64 {
    0.2126 * color.red + 0.7152 * color.green + 0.0722 * color.blue
}

fn rgb(value: &str) -> Option<Rgb> {
    let hex = value.strip_prefix('#')?;
    let channel_at = |start: usize, digits: usize| {
        let channel = hex.get(start..start + digits)?.repeat(3 - digits);
        u8::from_str_radix(&channel, 16).ok()
    };
    let (red, green, blue) = match hex.len() {
        3 => (channel_at(0, 1)?, channel_at(1, 1)?, channel_at(2, 1)?),
        6 | 8 => (channel_at(0, 2)?, channel_at(2, 2)?, channel_at(4, 2)?),
        _ => return None,
    };
    let unit = |channel: u8| f64::from(channel) / 255.0;
    Some(Rgb {
        red: unit(red),
        green: unit(green),
        blue: unit(blue),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_definition_wins_and_comments_are_ignored() {
        let colors = parse(&format!(
            "{FALLBACK}/* Generated */\n@define-color bg         #ECEFF4;\n@define-color border_glow rgba(136, 192, 208, 0.682);"
        ));
        assert_eq!(colors["bg"], "#ECEFF4");
        assert_eq!(
            colors["fg"], "#D8DEE9",
            "the fallback fills what the file lacks"
        );
        assert_eq!(colors["border_glow"], "rgba(136, 192, 208, 0.682)");
        assert!(luminance(rgb("#ECEFF4").unwrap()) > DARK_BELOW);
        assert!(luminance(rgb("#2E3440").unwrap()) < DARK_BELOW);
        assert!(luminance(rgb("#fff").unwrap()) > DARK_BELOW);
    }
}
