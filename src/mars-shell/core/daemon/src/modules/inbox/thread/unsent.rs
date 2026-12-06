use serde_json::Value;

use super::super::bubble::{self, FAILED};
use super::super::look::{int, text};
use super::msg::{MAIL, kind};
use super::outgoing::{Outgoing, Unsent, Words};
use super::{Msg, Thread};
use crate::util::py;

fn strings(m: &Msg, key: &str) -> Vec<String> {
    m.get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

impl Thread {
    pub(in super::super) fn unsent(&self, id: &str) -> Option<Unsent> {
        let b = self
            .bubbles
            .get(id)
            .filter(|b| id.starts_with("sending-") && int(b.msg.get("status")) == FAILED)?;
        let path = text(&b.msg, "media");
        let outgoing = if kind(&b.msg) == MAIL {
            Outgoing::Mail {
                everyone: py::truthy_opt(b.msg.get("everyone")),
                files: strings(&b.msg, "files"),
            }
        } else if !path.is_empty() && self.is_replies() {
            Outgoing::ReplyFile {
                path: path.to_string(),
                in_chat: py::truthy_opt(b.msg.get("in_chat")),
            }
        } else if !path.is_empty() {
            Outgoing::File {
                path: path.to_string(),
            }
        } else if self.is_replies() {
            Outgoing::Reply {
                in_chat: py::truthy_opt(b.msg.get("in_chat")),
            }
        } else {
            Outgoing::Text { preview: true }
        };
        let typed = text(&b.msg, "text");
        let typed = if path.is_empty() {
            typed
        } else {
            bubble::after_label(typed)
        };
        Some(Unsent {
            words: Words {
                shown: typed.to_string(),
                as_sent: text(&b.msg, "as_sent").to_string(),
                mentions: strings(&b.msg, "mentions"),
            },
            reply: text(&b.msg, "reply").to_string(),
            outgoing,
        })
    }

    pub(in super::super) fn drop_unsent(&mut self, id: &str) -> bool {
        if self.unsent(id).is_none() {
            return false;
        }
        self.take_out(id);
        true
    }
}
