use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::{Value, json};

use super::center::group_of;
use super::markup;
use super::note::{CRITICAL, INLINE_REPLY_ACTION, Note, Reply};
use crate::util::py;

const ACTIONS_SHOWN: usize = 3;
const MINUTE_S: f64 = 60.0;
const HOUR_S: f64 = 3600.0;
const DAY_S: f64 = 86400.0;

#[must_use]
pub(super) fn row(note: &Note, now_epoch_s: f64) -> Value {
    let theme_icons = if note.theme_icon.is_empty() {
        vec![]
    } else {
        vec![note.theme_icon.clone()]
    };
    let reply = note
        .reply_label()
        .map(|label| reply_row(label, note.reply.as_ref()));
    let buttons_beside_reply = ACTIONS_SHOWN - usize::from(reply.is_some());
    let actions: Vec<Value> = note
        .actions_but_default
        .iter()
        .filter(|(key, _)| key != INLINE_REPLY_ACTION)
        .take(buttons_beside_reply)
        .map(|(key, label)| json!([key, label]))
        .collect();
    json!({
        "id": note.id.to_string(),
        "app": note.app,
        "group": group_of(note),
        "icons": theme_icons,
        "picture": note.picture_file,
        "summary": py::split(&note.summary).join(" "),
        "body": markup::sanitize(&note.body_as_sent),
        "actions": actions,
        "reply": reply,
        "default": note.default,
        "urgency": note.urgency,
        "critical": note.urgency == CRITICAL,
        "code": note.code,
        "resident": note.resident,
        "transient": note.transient,
        "ts": epoch_ms(note.arrived_epoch_s),
        "time": ago(note.arrived_epoch_s, now_epoch_s),
    })
}

fn reply_row(label: &str, reply: Option<&Reply>) -> Value {
    let (state, text, error) = match reply {
        None => ("", "", ""),
        Some(Reply::Sending { text }) => ("sending", text.as_str(), ""),
        Some(Reply::Sent) => ("sent", "", ""),
        Some(Reply::Failed { text, error }) => ("failed", text.as_str(), error.as_str()),
    };
    json!({"label": label, "state": state, "text": text, "error": error})
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "Python's int(): toward zero; an epoch in ms is far inside i64"
)]
fn epoch_ms(epoch_s: f64) -> i64 {
    (epoch_s * 1000.0).trunc() as i64
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "whole minutes or hours below a day, far inside i64"
)]
fn whole(count: f64) -> i64 {
    count.floor() as i64
}

fn ago(arrived_epoch_s: f64, now_epoch_s: f64) -> String {
    let elapsed_s = (now_epoch_s - arrived_epoch_s).max(0.0).floor();
    if elapsed_s < MINUTE_S {
        "now".into()
    } else if elapsed_s < HOUR_S {
        format!("{}m ago", whole(elapsed_s / MINUTE_S))
    } else if elapsed_s < DAY_S {
        format!("{}h ago", whole(elapsed_s / HOUR_S))
    } else {
        Timestamp::from_millisecond(epoch_ms(arrived_epoch_s))
            .map(|arrived| {
                arrived
                    .to_zoned(TimeZone::system())
                    .strftime("%a %H:%M")
                    .to_string()
            })
            .unwrap_or_default()
    }
}
