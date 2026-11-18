use serde_json::{Map, Value, json};

use super::bridge::{self, BridgeError};
use super::chats::ChatKey;
use super::commands::arg_key;
use super::watching::marks_of;
use super::{Ev, Reader, now_s, reads};
use crate::mailbox::{Cmd, CmdError, Reply};
use crate::util::send_if_listening;

const CHAT_MARKS: &str = "inbox.chat_marks/";
const MEMBERS_WATCHED: usize = 100;

pub(super) fn is_chat_marks(topic: &str) -> bool {
    topic.starts_with(CHAT_MARKS)
}

impl Reader {
    pub(super) fn follow_chat_marks(&mut self, topic: &str, args: &[String]) {
        let [service, chat] = args else {
            self.ctx.state(topic, json!({"marks": {}}));
            return;
        };
        let key = ChatKey::of_chat(service, chat);
        self.watching
            .marks_topics
            .insert(topic.to_string(), key.clone());
        self.publish_chat_marks(&key);
    }

    pub(super) fn leave_chat_marks(&mut self, topic: &str) {
        self.watching.marks_topics.remove(topic);
        let (conversations, watching) = (&self.conversations, &mut self.watching);
        let marked: Vec<ChatKey> = watching.marks_topics.values().cloned().collect();
        watching
            .members
            .retain(|key, _| conversations.contains_key(key) || marked.contains(key));
    }

    pub(super) fn publish_chat_marks(&self, key: &ChatKey) {
        let now = now_s();
        let members = self.watching.members.get(key).into_iter().flatten();
        let marks: Map<String, Value> = members
            .filter_map(|member| {
                let known = self.watching.known(&key.service, member)?;
                Some((member.clone(), Value::Object(marks_of(known, now))))
            })
            .collect();
        let state = json!({ "marks": marks });
        for (topic, of) in &self.watching.marks_topics {
            if of == key {
                self.ctx.state(topic, state.clone());
            }
        }
    }

    fn member_marks(&self, service: &str, members: &mut [Value]) {
        let now = now_s();
        for member in members {
            let id = member["id"].as_str().unwrap_or_default().to_string();
            let known = self.watching.known(service, &id).cloned();
            if let Some(member) = member.as_object_mut() {
                member.extend(marks_of(&known.unwrap_or_default(), now));
            }
        }
    }

    pub(super) fn chat_info_watched(&self, cmd: Cmd) {
        let key = arg_key(&cmd);
        let Some(bus) = self.bus_of(&key.service) else {
            let missing = format!("no inbox service {}", key.service);
            return cmd.reply.err(CmdError::not_found(missing));
        };
        let (conn, tx) = (self.conn.clone(), self.tx.clone());
        self.ctx.spawn(async move {
            let args = [Value::from(key.chat.as_str())];
            let answer = bridge::call_json(&conn, &bus, "ChatInfo", &args).await;
            let reply = cmd.reply;
            send_if_listening(&tx, Ev::Details { key, answer, reply });
        });
    }

    pub(super) fn details_came(
        &mut self,
        key: &ChatKey,
        answer: Result<Value, BridgeError>,
        reply: Reply,
    ) {
        let info = match answer {
            Ok(info) => info.as_object().cloned().unwrap_or_default(),
            Err(why) => return reply.err(reads::failed(&why)),
        };
        let own = ChatKey::of_chat(&key.service, &key.chat);
        let known = self
            .conversations
            .get(&own)
            .map(|c| c.model.chat.clone())
            .unwrap_or_default();
        let mut shown = reads::details(&info, &known, &self.tz);
        let mut members = Vec::new();
        if let Some(rows) = shown["members"].as_array_mut() {
            self.member_marks(&key.service, rows);
            members = rows
                .iter()
                .filter_map(|member| member["id"].as_str().map(String::from))
                .take(MEMBERS_WATCHED)
                .collect();
        }
        reply.ok(shown);
        let marked = self.watching.marks_topics.values().any(|of| *of == own);
        if marked || self.conversations.contains_key(&own) {
            self.watching.members.insert(own.clone(), members);
            self.publish_chat_marks(&own);
        }
    }
}
