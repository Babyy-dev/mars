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
}
