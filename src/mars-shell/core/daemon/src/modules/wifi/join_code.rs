const QR_RESERVED: [char; 5] = ['\\', ';', ',', ':', '"'];

#[must_use]
pub(super) fn join_code_text(name: &str, password: &str) -> String {
    format!(
        "WIFI:T:WPA;S:{};P:{};;",
        qr_escaped(name),
        qr_escaped(password)
    )
}

fn qr_escaped(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if QR_RESERVED.contains(&character) {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_join_code_escapes_what_the_wifi_format_reserves() {
        assert_eq!(
            join_code_text("Home; \"5G\"", r"a\b:c,d"),
            r#"WIFI:T:WPA;S:Home\; \"5G\";P:a\\b\:c\,d;;"#
        );
    }
}
