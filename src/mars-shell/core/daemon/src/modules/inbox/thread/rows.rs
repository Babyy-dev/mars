use serde_json::{Value, json};

use super::super::look::{self, int, text};
use super::super::places::Maps;
use super::super::{availability, elsewhere, replies_rows};
use super::msg::drawn_map;
use super::{Bubble, Item, Msg, Thread};
use crate::util::py;

const FIELDS_FOLLOWING_THE_CHAT: [&str; 3] = ["labels", "draft", "huddle"];

impl Thread {
    #[cfg(test)]
    pub(super) fn has_messages(&self) -> bool {
        !self.bubbles.is_empty()
    }

    pub(super) fn shown_message(&self, id: &str, b: &Bubble, maps: &Maps) -> Msg {
        let mut row = b.msg.clone();
        row.extend(b.shown.clone());
        if let Some((latitude, longitude)) = drawn_map(&b.msg) {
            row.insert("map_tiles".into(), maps.shown(latitude, longitude).into());
        }
        if let Some(asked) = self.asked_fetches.get(id) {
            row.insert("fetching".into(), true.into());
            row.insert("stamp".into(), asked.asked_for.stamp().into());
            row.remove("ticks");
            row.insert("progress".into(), asked.share().into());
        }
        row
    }

    fn row_of(&self, id: &str, maps: &Maps, now: i64) -> Value {
        let b = &self.bubbles[id];
        let mut row = self.shown_message(id, b, maps);
        row.insert("type".into(), "msg".into());
        row.insert("run".into(), b.run.into());
        if let Some(first) = &b.shown_first_as {
            row.insert("list_id".into(), first.as_str().into());
        }
        if let Some(summary) = replies_rows::summary(&b.msg) {
            row.insert("replies".into(), summary);
        }
        if !self.is_replies() && py::truthy_opt(b.msg.get("in_chat")) {
            let parent = self.bubbles.get(text(&b.msg, "parent")).map(|p| &p.msg);
            row.insert(
                "in_chat_line".into(),
                replies_rows::in_chat_line(parent).into(),
            );
            row.insert(
                "in_chat_rich".into(),
                replies_rows::in_chat_rich(parent).into(),
            );
        }
        elsewhere::dress(&mut row, &b.msg, now, &self.tz);
        availability::dress_sender(&mut row, &b.msg);
        if let Some(members) = &b.album_members {
            let grid: Vec<Value> = members
                .iter()
                .skip(1)
                .filter_map(|m| Some((m, self.bubbles.get(m)?)))
                .map(|(m, member)| Value::Object(self.shown_message(m, member, maps)))
                .collect();
            row.insert("grid".into(), grid.into());
        }
        Value::Object(row)
    }

    fn in_topic(&self, id: &str, topic: Option<i64>) -> bool {
        topic.is_none_or(|topic| {
            self.bubbles
                .get(id)
                .is_some_and(|b| int(b.msg.get("topic")) == topic)
        })
    }

    pub(in super::super) fn rows(&self, now: i64, maps: &Maps, topic: Option<i64>) -> Vec<Value> {
        let mut out: Vec<Value> = Vec::with_capacity(self.items.len() + 3);
        if self.is_replies() {
            out.extend(self.head_rows(maps));
        }
        let mut day: Option<Value> = None;
        for item in &self.items {
            match item {
                Item::Day { n, ts } => {
                    let line = json!({"id": format!("#day/{n}"), "type": "day", "text": look::day_name(*ts, now, &self.tz)});
                    if topic.is_some() {
                        day = Some(line);
                    } else {
                        out.push(line);
                    }
                }
                Item::Unread { count } => {
                    out.extend(day.take());
                    out.push(
                        json!({"id": "#unread", "type": "unread", "text": self.unread_line(*count)}),
                    );
                }
                Item::Msg(id) if self.in_topic(id, topic) => {
                    out.extend(day.take());
                    out.push(self.row_of(id, maps, now));
                }
                Item::Msg(_) => {}
            }
        }

        if self.about.typing() {
            out.push(json!({"id": "#typing", "type": "typing"}));
        }
        out
    }

    pub(in super::super) fn state(&self) -> Value {
        let pins: Vec<Value> = self.pins.iter().map(|pin| json!({"id": pin.id, "line": if pin.line.is_empty() { "A message" } else { &pin.line }})).collect();
        let labels = self
            .chat
            .get("labels")
            .cloned()
            .unwrap_or_else(|| json!([]));
        json!({"loading": self.loading, "more": self.more, "about": self.about.text(), "typing": self.about.typing(),
               "chat": Value::Object(self.chat.clone()), "pins": pins, "labels": labels})
    }

    pub(in super::super) fn chat_changed(&mut self, chat: &Msg) -> bool {
        let mut changed = false;
        for field in FIELDS_FOLLOWING_THE_CHAT {
            let Some(now) = chat.get(field) else {
                continue;
            };
            if self.chat.get(field) != Some(now) {
                self.chat.insert(field.into(), now.clone());
                changed = true;
            }
        }
        changed
    }

    #[cfg(test)]
    pub(super) fn snapshot(&self, now: i64) -> Value {
        let mut out = Vec::new();
        for item in &self.items {
            out.push(match item {
                Item::Day { ts, .. } => json!(["day", look::day_name(*ts, now, &self.tz)]),
                Item::Unread { count } => json!(["unread", self.unread_line(*count)]),
                Item::Msg(id) => {
                    let b = &self.bubbles[id];
                    json!([
                        "msg",
                        id,
                        b.run,
                        b.album_members.as_ref().map(|m| m[1..].to_vec())
                    ])
                }
            });
        }
        if self.about.typing() {
            out.push(json!(["typing"]));
        }
        Value::Array(out)
    }

    fn unread_line(&self, count: usize) -> String {
        let (one, many) = if self.is_replies() {
            ("reply", "replies")
        } else {
            ("message", "messages")
        };
        let noun = if count == 1 { one } else { many };
        format!("{count} unread {noun}")
    }
}
