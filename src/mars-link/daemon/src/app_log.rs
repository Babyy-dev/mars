use std::fmt::Display;

use serde_json::Value;

const MOST_LINES: usize = 200;
const LONGEST_LINE: usize = 300;

pub(crate) fn lines(body: &Value) -> Vec<String> {
    body.get("lines")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .take(MOST_LINES)
        .map(|line| {
            line.chars()
                .filter(|c| !c.is_control())
                .take(LONGEST_LINE)
                .collect()
        })
        .collect()
}

pub(crate) fn write(peer: impl Display, body: &Value) {
    for line in lines(body) {
        log::info!("{peer} app: {line}");
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_the_lines() {
        let body = json!({ "lines": ["a", "b"] });
        assert_eq!(lines(&body), ["a", "b"]);
    }

    #[test]
    fn drops_what_is_not_a_line() {
        assert!(lines(&json!({})).is_empty());
        assert!(lines(&json!({ "lines": "a" })).is_empty());
        assert_eq!(lines(&json!({ "lines": [1, "a", null] })), ["a"]);
    }

    #[test]
    fn bounds_and_cleans_the_lines() {
        let many: Vec<String> = (0..500).map(|n| n.to_string()).collect();
        assert_eq!(lines(&json!({ "lines": many })).len(), MOST_LINES);
        let long = "x".repeat(1000);
        assert_eq!(lines(&json!({ "lines": [long] }))[0].len(), LONGEST_LINE);
        assert_eq!(lines(&json!({ "lines": ["a\nb\u{1b}c"] })), ["abc"]);
    }
}
