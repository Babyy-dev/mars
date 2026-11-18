use jiff::tz::TimeZone;
use serde_json::{Map, Value, json};

use super::look::{self, int, text};
use super::markup;
use crate::modules::vpn::model::truthy;

const SECONDS_PER_MINUTE: i64 = 60;
const PARENT_WORDS_SHOWN: usize = 60;
const NO_PARENT_WORDS: &str = "replied to a thread";

pub(super) fn count_line(count: i64) -> String {
    if count == 1 {
        "1 reply".into()
    } else {
        format!("{count} replies")
    }
}

fn last_reply_line(at: i64, now: i64, tz: &TimeZone) -> String {
    if at == 0 {
        return String::new();
    }
    let when = match look::days_ago(at, now, tz) {
        _ if now - at < SECONDS_PER_MINUTE => "just now".into(),
        d if d <= 0 => look::ago(at, now, tz),
        1 => "yesterday".into(),
        d if d < 7 => format!("on {}", look::fmt(at, tz, "%A")),
        _ => format!("on {}", look::fmt(at, tz, "%-d %b")),
    };
    format!("Last reply {when}")
}

fn repliers(m: &Map<String, Value>) -> Vec<Value> {
    let face = |pair: &Value| {
        let field = |i: usize| pair.get(i).and_then(Value::as_str).unwrap_or_default();
        json!({"name": field(0), "picture": field(1)})
    };
    m.get("repliers")
        .and_then(Value::as_array)
        .map(|people| people.iter().map(face).collect())
        .unwrap_or_default()
}

pub(super) fn summary(m: &Map<String, Value>, now: i64, tz: &TimeZone) -> Option<Value> {
    let count = int(Some(m.get("replies")?));
    if count <= 0 {
        return Some(Value::Null);
    }
    Some(json!({
        "count": count,
        "people": repliers(m),
        "last": last_reply_line(int(m.get("last_reply")), now, tz),
        "unread": int(m.get("unread_replies")),
        "following": truthy(m.get("following")),
    }))
}

fn parent_words(parent: &Map<String, Value>) -> Option<String> {
    let words = look::plain(text(parent, "text"));
    if words.is_empty() {
        return None;
    }
    let mut shown: String = words.chars().take(PARENT_WORDS_SHOWN).collect();
    if words.chars().count() > PARENT_WORDS_SHOWN {
        shown.push('…');
    }
    Some(shown)
}

pub(super) fn in_chat_line(parent: Option<&Map<String, Value>>) -> String {
    match parent.and_then(parent_words) {
        Some(words) => format!("{NO_PARENT_WORDS}: {words}"),
        None => NO_PARENT_WORDS.into(),
    }
}

pub(super) fn in_chat_rich(parent: Option<&Map<String, Value>>) -> String {
    let Some((parent, words)) = parent.and_then(|p| Some((p, parent_words(p)?))) else {
        return NO_PARENT_WORDS.into();
    };
    format!(
        "{NO_PARENT_WORDS}: {}",
        markup::message_rich(&words, parent)
    )
}

pub(super) fn parent_of(m: &Map<String, Value>) -> &str {
    if text(m, "origin").is_empty() {
        text(m, "parent")
    } else {
        ""
    }
}
