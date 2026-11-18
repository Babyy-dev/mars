use std::str::Chars;

enum Token {
    Text(String),
    Open,
    Close,
}

fn tokens(text: &str) -> Vec<Token> {
    let mut found = Vec::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '{' => found.push(Token::Open),
            '}' => found.push(Token::Close),
            '"' => found.push(Token::Text(quoted(&mut chars))),
            _ => {}
        }
    }
    found
}

fn quoted(chars: &mut Chars<'_>) -> String {
    let mut text = String::new();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => text.extend(chars.next().map(unescaped)),
            _ => text.push(c),
        }
    }
    text
}

fn unescaped(escaped: char) -> char {
    match escaped {
        'n' => '\n',
        't' => '\t',
        other => other,
    }
}

#[must_use]
pub(super) fn pairs_at(text: &str, depth: usize) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    let mut level = 0_usize;
    let mut key: Option<String> = None;
    for token in tokens(text) {
        match token {
            Token::Open => {
                level += 1;
                key = None;
            }
            Token::Close => {
                level = level.saturating_sub(1);
                key = None;
            }
            Token::Text(text) => match key.take() {
                Some(key) if level == depth => pairs.push((key, text)),
                Some(_) => {}
                None => key = Some(text),
            },
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = "\"AppState\"\n{\n\t\"appid\"\t\t\"70\"\n\t\"name\"\t\t\"Half \\\"Life\\\"\"\n\t\"InstalledDepots\"\n\t{\n\t\t\"71\"\n\t\t{\n\t\t\t\"size\"\t\t\"9\"\n\t\t}\n\t}\n\t\"installdir\"\t\t\"C:\\\\Games\"\n}\n";

    fn pair(key: &str, value: &str) -> (String, String) {
        (key.to_string(), value.to_string())
    }

    #[test]
    fn pairs_come_from_one_depth_only() {
        assert_eq!(
            pairs_at(MANIFEST, 1),
            [
                pair("appid", "70"),
                pair("name", "Half \"Life\""),
                pair("installdir", "C:\\Games"),
            ]
        );
        assert_eq!(pairs_at(MANIFEST, 3), [pair("size", "9")]);
    }
}
