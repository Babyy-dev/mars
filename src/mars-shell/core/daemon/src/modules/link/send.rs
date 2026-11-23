use serde_json::Value;

use crate::mailbox::CmdError;
use crate::util::file_uri;

const FILE_SCHEME: &str = "file://";
const SAFE_WEB_SCHEME: &str = "https://";
const WEB_SCHEMES: [&str; 2] = ["http://", "https://"];
const NOTHING_TO_SEND: &str = "urls: file, http or https links, or text";
const KEY_NEEDED: &str = "key: a device's key";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Delivery {
    Files(Vec<String>),
    Picture(String),
    Link(String),
    Text(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Offered {
    Picture,
    NoPicture,
}

pub(super) fn key(args: &Value) -> Result<&str, CmdError> {
    args.get("key")
        .and_then(Value::as_str)
        .filter(|key| !key.is_empty())
        .ok_or_else(|| CmdError::bad_request(KEY_NEEDED.into()))
}

#[must_use]
pub(super) fn chooses_files(args: &Value) -> bool {
    let given = |name: &str| match args.get(name) {
        Some(Value::Array(urls)) => !urls.is_empty(),
        Some(Value::String(text)) => !text.is_empty(),
        _ => false,
    };
    !given("urls") && !given("text")
}

pub(super) fn deliveries(args: &Value, offered: Offered) -> Result<Vec<Delivery>, CmdError> {
    let urls: Vec<&str> = args
        .get("urls")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut files = Vec::new();
    let mut deliveries = Vec::new();
    for url in urls {
        match delivery_of(url, offered) {
            Some(Delivery::Files(paths)) => files.extend(paths),
            Some(delivery) => deliveries.push(delivery),
            None => {}
        }
    }
    if !files.is_empty() {
        deliveries.insert(0, Delivery::Files(files));
    }
    if let Some(text) = args
        .get("text")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
    {
        deliveries.push(Delivery::Text(text.to_string()));
    }
    if deliveries.is_empty() {
        return Err(CmdError::bad_request(NOTHING_TO_SEND.into()));
    }
    Ok(deliveries)
}

fn delivery_of(url: &str, offered: Offered) -> Option<Delivery> {
    if let Some(after_scheme) = url.strip_prefix(FILE_SCHEME) {
        return file_uri::path(after_scheme).map(|path| Delivery::Files(vec![path]));
    }
    if !WEB_SCHEMES.iter().any(|scheme| url.starts_with(scheme)) {
        return None;
    }
    if offered == Offered::Picture && url.starts_with(SAFE_WEB_SCHEME) {
        return Some(Delivery::Picture(url.to_string()));
    }
    Some(Delivery::Link(url.to_string()))
}

#[must_use]
pub(super) fn files_name(paths: &[String]) -> String {
    let first = paths
        .first()
        .and_then(|path| path.rsplit('/').next())
        .unwrap_or_default();
    match paths.len() {
        0 | 1 => first.to_string(),
        count => format!("{first} and {} more", count - 1),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn files_go_together_links_open_and_text_is_copied() {
        let args = json!({
            "key": "k",
            "urls": ["file:///home/x/a%20b.jpg", "https://example.org/page", "file:///tmp/c.pdf", "ftp://x/y"],
            "text": "hello",
        });
        assert_eq!(
            deliveries(&args, Offered::NoPicture).unwrap(),
            [
                Delivery::Files(vec!["/home/x/a b.jpg".into(), "/tmp/c.pdf".into()]),
                Delivery::Link("https://example.org/page".into()),
                Delivery::Text("hello".into()),
            ]
        );
    }

    #[test]
    fn a_picture_dragged_from_the_web_is_fetched_only_over_https() {
        let args = json!({"key": "k", "urls": ["https://example.org/cat.png", "http://example.org/dog.png"]});
        assert_eq!(
            deliveries(&args, Offered::Picture).unwrap(),
            [
                Delivery::Picture("https://example.org/cat.png".into()),
                Delivery::Link("http://example.org/dog.png".into()),
            ]
        );
    }

    #[test]
    fn nothing_sendable_is_a_bad_request() {
        let refused = deliveries(
            &json!({"key": "k", "urls": ["mailto:a@b"]}),
            Offered::NoPicture,
        );
        assert_eq!(refused.unwrap_err().code, "bad_request");
        assert_eq!(key(&json!({"urls": []})).unwrap_err().code, "bad_request");
    }

    #[test]
    fn nothing_given_opens_the_file_chooser() {
        assert!(chooses_files(&json!({"key": "k"})));
        assert!(chooses_files(&json!({"key": "k", "urls": [], "text": ""})));
        assert!(!chooses_files(&json!({"key": "k", "text": "hi"})));
        assert!(!chooses_files(&json!({"key": "k", "urls": ["mailto:a@b"]})));
    }

    #[test]
    fn several_files_are_named_by_the_first() {
        assert_eq!(files_name(&["/a/x.jpg".into()]), "x.jpg");
        assert_eq!(
            files_name(&["/a/x.jpg".into(), "/b/y".into(), "/c/z".into()]),
            "x.jpg and 2 more"
        );
    }
}
