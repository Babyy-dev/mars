use serde_json::{Map, Value, json};

use super::look::{int, text};
use super::markup;
use crate::util::py;

fn activity_line(activity: &str, m: &Map<String, Value>) -> String {
    match activity {
        "mention" => "mentioned you".into(),
        "reaction" => match py::split(text(m, "reactions")).first() {
            Some(emoji) => format!("reacted {} to yours", markup::emoji_style(emoji)),
            None => "reacted to yours".into(),
        },
        "reply" => "replied".into(),
        "invite" => "invited you".into(),
        _ => String::new(),
    }
}

pub(super) fn dress(row: &mut Map<String, Value>, m: &Map<String, Value>) {
    let origin = text(m, "origin");
    if origin.is_empty() {
        return;
    }
    let (id, parent) = (text(m, "id"), text(m, "parent"));
    let replies_of = if !parent.is_empty() {
        parent
    } else if int(m.get("replies")) > 0 {
        id
    } else {
        ""
    };
    row.insert(
        "opens".into(),
        json!({"chat": origin, "parent": replies_of, "message": id}),
    );
    let activity = text(m, "activity");
    if !activity.is_empty() {
        row.insert("activity_line".into(), activity_line(activity, m).into());
    }
}
