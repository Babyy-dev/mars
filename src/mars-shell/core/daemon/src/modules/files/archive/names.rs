const CP437_HIGH: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Legacy {
    Cp437,
    Lossy,
}

impl Legacy {
    #[must_use]
    pub(crate) fn for_format(format: &str) -> Legacy {
        if format.starts_with("ZIP") {
            Legacy::Cp437
        } else {
            Legacy::Lossy
        }
    }
}

fn decoded(raw: &[u8], legacy: Legacy) -> String {
    if let Ok(text) = std::str::from_utf8(raw) {
        return text.to_string();
    }
    match legacy {
        Legacy::Lossy => String::from_utf8_lossy(raw).into_owned(),
        Legacy::Cp437 => raw
            .iter()
            .map(|&byte| {
                if byte < 0x80 {
                    char::from(byte)
                } else {
                    CP437_HIGH
                        .chars()
                        .nth(usize::from(byte - 0x80))
                        .unwrap_or(char::REPLACEMENT_CHARACTER)
                }
            })
            .collect(),
    }
}

#[must_use]
pub(crate) fn shown_path(raw: &[u8], legacy: Legacy) -> Option<String> {
    let text = decoded(raw, legacy);
    let mut parts = Vec::new();
    for part in text.split('/') {
        match part {
            "" | "." => {}
            ".." => return None,
            part if part.contains('\0') => return None,
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Spelling {
    AsShown,
    Led,
    Altered,
}

#[must_use]
pub(crate) fn spelling_of(raw: &[u8], shown: &str) -> Spelling {
    let bare = raw.strip_suffix(b"/").unwrap_or(raw);
    if bare == shown.as_bytes() {
        return Spelling::AsShown;
    }
    let mut rest = bare;
    while let Some(after) = rest.strip_prefix(b"/") {
        rest = after;
    }
    while let Some(after) = rest.strip_prefix(b"./") {
        rest = after;
    }
    if rest == shown.as_bytes() {
        Spelling::Led
    } else {
        Spelling::Altered
    }
}

#[must_use]
pub(crate) fn is_within(inner: &str, top: &str) -> bool {
    inner == top
        || inner
            .strip_prefix(top)
            .is_some_and(|rest| rest.starts_with('/'))
}

#[must_use]
pub(crate) fn overlap(one: &str, other: &str) -> bool {
    is_within(one, other) || is_within(other, one)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_made_relative_and_climbing_ones_are_refused() {
        assert_eq!(
            shown_path(b"dir/a.txt", Legacy::Lossy).as_deref(),
            Some("dir/a.txt")
        );
        assert_eq!(
            shown_path(b"/abs.txt", Legacy::Lossy).as_deref(),
            Some("abs.txt")
        );
        assert_eq!(
            shown_path(b"a//b/./c/", Legacy::Lossy).as_deref(),
            Some("a/b/c")
        );
        assert_eq!(shown_path(b"../escape.txt", Legacy::Lossy), None);
        assert_eq!(shown_path(b"a/../../b", Legacy::Lossy), None);
        assert_eq!(shown_path(b"./", Legacy::Lossy).as_deref(), Some(""));
    }

    #[test]
    fn zip_names_without_the_utf8_flag_are_cp437() {
        assert_eq!(
            shown_path(b"Gr\x81\xe1e/na\x8bve.txt", Legacy::Cp437).as_deref(),
            Some("Grüße/naïve.txt")
        );
        assert_eq!(
            shown_path("ünï".as_bytes(), Legacy::Cp437).as_deref(),
            Some("ünï")
        );
        assert_eq!(CP437_HIGH.chars().count(), 128);
    }

    #[test]
    fn stored_names_are_told_apart_from_shown_ones() {
        let spelled = |raw: &[u8]| {
            let shown = shown_path(raw, Legacy::Cp437).unwrap_or_default();
            spelling_of(raw, &shown)
        };
        assert_eq!(spelled(b"dir/a.txt"), Spelling::AsShown);
        assert_eq!(spelled(b"dir/"), Spelling::AsShown);
        assert_eq!(spelled(b"./dir/a.txt"), Spelling::Led);
        assert_eq!(spelled(b"/abs.txt"), Spelling::Led);
        assert_eq!(spelled(b"dir//a.txt"), Spelling::Altered);
        assert_eq!(spelled(b"dir/./a.txt"), Spelling::Altered);
        assert_eq!(spelled(b"Gr\x81\xe1e.txt"), Spelling::Altered);
    }
}
