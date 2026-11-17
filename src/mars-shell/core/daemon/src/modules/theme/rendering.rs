use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::{Captures, Regex};
use toml_edit::{DocumentMut, Item};

use super::schemes::{self, ACCENT, BASE_FILE, SchemeError};
use super::settings_file::ThemeChoice;

const SECTIONS: [&str; 2] = ["colors", "terminal"];
const OPAQUE: &str = "FF";
const COLORS_TEMPLATE: &str = "templates/colors.css";
const ANSI_COLOURS: usize = 16;

static PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\{\{\s*([A-Za-z0-9_]+)(?:\.([a-z]+))?\s*\}\}").expect("a valid pattern")
});

#[derive(Clone, Debug, PartialEq, Eq)]
struct Colour {
    rgb: String,
    alpha: String,
}

impl Colour {
    fn from_hex(value: &str) -> Option<Colour> {
        let digits = value.strip_prefix('#')?;
        if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let (rgb, alpha) = match digits.len() {
            6 => (digits, OPAQUE),
            8 => digits.split_at(6),
            _ => return None,
        };
        Some(Colour {
            rgb: rgb.to_ascii_uppercase(),
            alpha: alpha.to_ascii_uppercase(),
        })
    }

    fn channel(&self, at: usize) -> u8 {
        u8::from_str_radix(&self.rgb[at..at + 2], 16).expect("six checked hex digits")
    }

    fn alpha_unit(&self) -> f64 {
        f64::from(u8::from_str_radix(&self.alpha, 16).expect("two checked hex digits")) / 255.0
    }

    fn formatted(&self, filter: Option<&str>) -> Option<String> {
        let rgb = || {
            format!(
                "{}, {}, {}",
                self.channel(0),
                self.channel(2),
                self.channel(4)
            )
        };
        Some(match filter {
            None => format!("#{}", self.rgb),
            Some("strip") => self.rgb.clone(),
            Some("rgba") => format!("{}{}", self.rgb, self.alpha),
            Some("rgb") => rgb(),
            Some("alpha") => three_significant(self.alpha_unit()),
            Some("css") if self.alpha == OPAQUE => format!("#{}", self.rgb),
            Some("css") => format!("rgba({}, {})", rgb(), three_significant(self.alpha_unit())),
            Some(_) => return None,
        })
    }
}

#[must_use]
fn three_significant(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    let mut decimals = 2;
    let mut scaled = value.abs();
    while scaled < 1.0 {
        scaled *= 10.0;
        decimals += 1;
    }
    let text = format!("{value:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    }
}

fn raw_values(
    document: &DocumentMut,
    section: &str,
    into: &mut BTreeMap<String, String>,
    path: &Path,
) -> Result<(), SchemeError> {
    let Some(table) = document.get(section).and_then(Item::as_table) else {
        return Ok(());
    };
    for (key, value) in table {
        let text = value.as_str().ok_or_else(|| SchemeError::Wrong {
            path: path.to_path_buf(),
            what: format!("[{section}] {key}: a string"),
        })?;
        into.insert(key.to_string(), text.to_string());
    }
    Ok(())
}

fn merged_raw(
    source: &Path,
    scheme: &str,
    accent: &str,
) -> Result<BTreeMap<String, String>, SchemeError> {
    let base_path = source.join(BASE_FILE);
    let base = schemes::document_at(&base_path)?;
    let scheme_path = schemes::schemes_dir(source).join(format!("{scheme}.toml"));
    let scheme_document = schemes::document_at(&scheme_path)?;
    let mut raw = BTreeMap::new();
    for section in SECTIONS {
        let mut merged = BTreeMap::new();
        raw_values(&base, section, &mut merged, &base_path)?;
        raw_values(&scheme_document, section, &mut merged, &scheme_path)?;
        for (key, value) in merged {
            if raw.insert(key.clone(), value).is_some() {
                return Err(SchemeError::Wrong {
                    path: scheme_path.clone(),
                    what: format!("'{key}' is defined in both [colors] and [terminal]"),
                });
            }
        }
    }
    if accent != ACCENT {
        if !raw.contains_key(accent) {
            return Err(SchemeError::UnknownRole(accent.to_string()));
        }
        raw.insert(ACCENT.to_string(), accent.to_string());
    }
    Ok(raw)
}

fn is_alpha(digits: &str) -> bool {
    digits.len() == 2 && digits.chars().all(|c| c.is_ascii_hexdigit())
}

fn resolved(raw: &BTreeMap<String, String>, key: &str) -> Option<Colour> {
    let mut seen = Vec::new();
    let mut current = key;
    let mut alpha: Option<String> = None;
    loop {
        let value = raw.get(current)?;
        if let Some(colour) = Colour::from_hex(value) {
            return Some(Colour {
                alpha: alpha.unwrap_or(colour.alpha),
                rgb: colour.rgb,
            });
        }
        if seen.contains(&current) {
            return None;
        }
        seen.push(current);
        current = match value.split_once('/') {
            Some((name, digits)) if is_alpha(digits) => {
                alpha.get_or_insert_with(|| digits.to_ascii_uppercase());
                name
            }
            Some(_) => return None,
            None => value,
        };
    }
}

fn rendered(template: &str, raw: &BTreeMap<String, String>) -> Result<String, String> {
    let mut failure = None;
    let text = PLACEHOLDER.replace_all(template, |found: &Captures<'_>| {
        let key = &found[1];
        let filter = found.get(2).map(|filter| filter.as_str());
        let colour = resolved(raw, key).and_then(|colour| colour.formatted(filter));
        colour.unwrap_or_else(|| {
            failure.get_or_insert_with(|| found[0].to_string());
            String::new()
        })
    });
    match failure {
        Some(placeholder) => Err(placeholder),
        None => Ok(text.into_owned()),
    }
}

#[must_use]
pub(super) fn ansi(source: &Path, scheme: &str) -> Option<Vec<String>> {
    let raw = merged_raw(source, scheme, ACCENT).ok()?;
    (0..ANSI_COLOURS)
        .map(|index| {
            resolved(&raw, &format!("color{index}")).map(|colour| format!("#{}", colour.rgb))
        })
        .collect()
}

pub(super) fn colors_css(source: &Path, choice: &ThemeChoice) -> Result<String, SchemeError> {
    let scheme = schemes::chosen_scheme(Some(source), choice);
    if !schemes::is_scheme_id(&scheme) {
        return Err(SchemeError::NotFound(scheme));
    }
    let raw = merged_raw(source, &scheme, &schemes::chosen_accent(choice))?;
    let template_path = source.join(COLORS_TEMPLATE);
    let template = std::fs::read_to_string(&template_path).map_err(|error| SchemeError::Io {
        path: template_path.clone(),
        source: error,
    })?;
    rendered(&template, &raw).map_err(|placeholder| SchemeError::Wrong {
        path: template_path,
        what: format!("{placeholder} isn't a colour of {scheme}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_reads_as_python_three_significant_digits() {
        let glow = Colour::from_hex("#40FFA9AE").unwrap();
        assert_eq!(
            glow.formatted(Some("css")).unwrap(),
            "rgba(64, 255, 169, 0.682)"
        );
        assert_eq!(
            Colour::from_hex("#00000080")
                .unwrap()
                .formatted(Some("alpha"))
                .unwrap(),
            "0.502"
        );
        assert_eq!(
            Colour::from_hex("#00000001")
                .unwrap()
                .formatted(Some("alpha"))
                .unwrap(),
            "0.00392"
        );
        assert_eq!(
            Colour::from_hex("#0000001A")
                .unwrap()
                .formatted(Some("alpha"))
                .unwrap(),
            "0.102"
        );
        assert_eq!(
            Colour::from_hex("#2e3440")
                .unwrap()
                .formatted(Some("css"))
                .unwrap(),
            "#2E3440"
        );
        assert_eq!(three_significant(0.1), "0.1");
    }

    #[test]
    fn names_resolve_through_references_and_unknown_ones_fail() {
        let raw: BTreeMap<String, String> =
            [("bg", "#2E3440"), ("background", "bg"), ("loop", "loop")]
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .into();
        assert_eq!(
            rendered("x {{ background.strip }} y", &raw).unwrap(),
            "x 2E3440 y"
        );
        assert_eq!(rendered("{{loop}}", &raw).unwrap_err(), "{{loop}}");
        let raw: BTreeMap<String, String> = [
            ("accent", "#88C0D0"),
            ("glow", "accent/ae"),
            ("faint", "glow/40"),
            ("bad", "accent/4"),
        ]
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .into();
        assert_eq!(rendered("{{glow.rgba}}", &raw).unwrap(), "88C0D0AE");
        assert_eq!(rendered("{{faint.rgba}}", &raw).unwrap(), "88C0D040");
        assert_eq!(rendered("{{bad}}", &raw).unwrap_err(), "{{bad}}");
        assert_eq!(
            rendered("{{wallpaper}}", &raw).unwrap_err(),
            "{{wallpaper}}"
        );
    }
}
