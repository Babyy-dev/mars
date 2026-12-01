use std::env;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::json;

use super::act::Act;
use super::row::Row;
use super::settings::py_title;
use super::text;
use super::text::WORD;
use crate::util::colour::{Rgba, hls_of};
use crate::util::py;

const WEB_PREFIX: &str = "?";
const SHELL_PREFIX: &str = ":sh";
const ENGINES: [(&str, &str, &str); 3] = [
    ("Google", "https://www.google.com/search?q=", "\u{f1a0}"),
    ("DuckDuckGo", "https://duckduckgo.com/?q=", "\u{f002}"),
    (
        "YouTube",
        "https://www.youtube.com/results?search_query=",
        "\u{f16a}",
    ),
];
const DEFAULT_SHELL: &str = "/bin/sh";
const QUOTE_SAFE: &[u8] = b"_.-~";
const UPPER_HEX_DIGITS: &[u8; 16] = b"0123456789ABCDEF";
const GLYPH_SHELL: &str = "\u{f120}";
const WEB_SCORE: f64 = 100.0;
const WEB_FALLBACK: f64 = 1.0;
const SHELL_SCORE: f64 = 100.0;
const COLOR_SCORE: f64 = 110.0;
const SYMBOL_STEP: f64 = 0.01;
const SYMBOL_WEIGHT: f64 = 0.6;
const SYMBOLS_SHOWN: usize = 3;
const SYMBOL_MIN: usize = 3;
static HEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^#?([0-9a-fA-F]{6}|[0-9a-fA-F]{3})$").expect("the hex colour pattern is valid")
});
static RGB: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^rgba?\(\s*([0-9]{1,3})\s*,?\s*([0-9]{1,3})\s*,?\s*([0-9]{1,3})")
        .expect("the rgb() pattern is a valid regex")
});

struct Symbol {
    glyph: char,
    spaced_name: String,
}

static SYMBOLS: LazyLock<Vec<Symbol>> = LazyLock::new(|| {
    include_str!("symbols.tsv")
        .lines()
        .filter_map(|line| {
            let (glyph, name) = line.split_once('\t')?;
            Some(Symbol {
                glyph: glyph.chars().next()?,
                spaced_name: format!(" {name}"),
            })
        })
        .collect()
});

#[must_use]
pub(super) fn prefixed(text: &str) -> bool {
    text.starts_with(WEB_PREFIX) || text.starts_with(&format!("{SHELL_PREFIX} "))
}

#[must_use]
pub(super) fn rows(text: &str, words: &[String], others: usize) -> Vec<Row> {
    if let Some(query) = text.strip_prefix(WEB_PREFIX) {
        return web(py::strip(query), WEB_SCORE);
    }
    if text.starts_with(&format!("{SHELL_PREFIX} ")) {
        return shell(py::strip(&text[SHELL_PREFIX.len()..]));
    }
    let trimmed = py::strip(text);
    let mut out = color(trimmed);
    out.extend(symbols(words));
    if others == 0 && out.is_empty() && !trimmed.is_empty() {
        out.extend(web(trimmed, WEB_FALLBACK).into_iter().take(1));
    }
    out
}

fn web(query: &str, score: f64) -> Vec<Row> {
    if query.is_empty() {
        return vec![];
    }
    ENGINES
        .iter()
        .enumerate()
        .map(|(rank, (name, search_url, glyph))| {
            let mut row = Row::new(
                query.to_string(),
                "Web",
                score - rank as f64,
                format!("web:{name}"),
            );
            row.sub = format!("Search {name}");
            row.glyph = (*glyph).to_string();
            let uri = format!("{search_url}{}", quote_plus(query));
            row.act = Some(Act::command("spawn.open", json!({"uri": uri})));
            row
        })
        .collect()
}

fn shell(command: &str) -> Vec<Row> {
    if command.is_empty() {
        return vec![];
    }
    let mut row = Row::new(
        command.to_string(),
        "Shell",
        SHELL_SCORE,
        "shell".to_string(),
    );
    row.glyph = GLYPH_SHELL.into();
    row.alt = true;
    row.alt_hint = "in a terminal".into();
    let shell = env::var("SHELL").unwrap_or_else(|_| DEFAULT_SHELL.to_string());
    row.act = Some(Act::command(
        "spawn.cmd",
        json!({"argv": [shell, "-c", command], "app": true}),
    ));
    let staying_open = format!("{command}; exec {shell}");
    row.alt_act = Some(Act::command(
        "spawn.cmd",
        json!({"argv": [shell, "-c", staying_open], "terminal": true}),
    ));
    vec![row]
}

fn quote_plus(text: &str) -> String {
    let mut quoted = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || QUOTE_SAFE.contains(&byte) {
            quoted.push(char::from(byte));
        } else if byte == b' ' {
            quoted.push('+');
        } else {
            quoted.push('%');
            quoted.push(char::from(UPPER_HEX_DIGITS[usize::from(byte >> 4)]));
            quoted.push(char::from(UPPER_HEX_DIGITS[usize::from(byte & 0x0f)]));
        }
    }
    quoted
}

fn parse_color(text: &str) -> Option<Rgba> {
    if let Some(m) = HEX.captures(text) {
        let digits = &m[1];
        if !text.starts_with('#') && reads_as_word(digits) {
            return None;
        }
        return Rgba::from_hex(&format!("#{digits}"));
    }
    let lowered = text::lower(text);
    let m = RGB.captures(&lowered)?;
    let channel = |group: usize| m[group].parse::<u8>().unwrap_or(u8::MAX);
    Some(Rgba {
        red: channel(1),
        green: channel(2),
        blue: channel(3),
        alpha: u8::MAX,
    })
}

fn reads_as_word(hex_digits: &str) -> bool {
    hex_digits.bytes().all(|byte| byte.is_ascii_alphabetic())
}

fn color(text: &str) -> Vec<Row> {
    let Some(parsed) = parse_color(text) else {
        return vec![];
    };
    let hex = parsed.hex();
    let rgb = format!("rgb({}, {}, {})", parsed.red, parsed.green, parsed.blue);
    let hls = hls_of(parsed.units());
    let hsl = format!(
        "hsl({:.0}, {:.0}%, {:.0}%)",
        hls.hue * 360.0,
        hls.saturation * 100.0,
        hls.lightness * 100.0
    );
    let mut row = Row::new(hex.clone(), "Color", COLOR_SCORE, "color".to_string());
    row.sub = format!("{rgb} · {hsl}");
    row.act = Some(Act::copy(&hex));
    row.alt_act = Some(Act::copy(&rgb));
    row.swatch = hex;
    row.alt = true;
    row.alt_hint = "copy rgb()".into();
    vec![row]
}

fn symbols(words: &[String]) -> Vec<Row> {
    if words.iter().map(|w| w.chars().count()).sum::<usize>() < SYMBOL_MIN {
        return vec![];
    }
    let word_starts: Vec<String> = words.iter().map(|w| format!(" {w}")).collect();
    let mut shortest_first: Vec<(usize, char, &str)> = SYMBOLS
        .iter()
        .filter(|symbol| {
            word_starts
                .iter()
                .all(|start| symbol.spaced_name.contains(start.as_str()))
        })
        .map(|symbol| {
            let name = symbol.spaced_name.trim_matches(' ');
            (symbol.spaced_name.chars().count(), symbol.glyph, name)
        })
        .collect();
    shortest_first.sort_unstable();
    shortest_first
        .into_iter()
        .take(SYMBOLS_SHOWN)
        .enumerate()
        .map(|(rank, (_, glyph, name))| {
            let score = WORD * SYMBOL_WEIGHT - rank as f64 * SYMBOL_STEP;
            let mut row = Row::new(py_title(name), "Symbol", score, format!("sym:{glyph}"));
            row.glyph = glyph.to_string();
            row.act = Some(Act::copy(&row.glyph));
            row.sub = format!("U+{:04X}", u32::from(glyph));
            row
        })
        .collect()
}
