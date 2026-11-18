use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use super::chats::ChatKey;
use super::thread::{self, Call, Thread};
use super::{Reader, Tag, look, now_s, obj};
use crate::modules::vpn::model::truthy;

const PINS_WAIT: Duration = Duration::from_millis(400);
const VIEWING_EVERY: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    Waiting,
    AskedForChat,
    Open,
}

pub(super) struct Conversation {
    pub model: Thread,
    pub topics: BTreeSet<String>,
    pub phase: Phase,
    pub pins_at: Option<Instant>,
    pub viewing_at: Option<Instant>,
}

impl Conversation {
    pub(super) fn is_open(&self) -> bool {
        self.phase == Phase::Open
    }
}

fn unknown_chat(id: &str) -> Map<String, Value> {
    json!({"id": id}).as_object().cloned().unwrap_or_default()
}

pub(super) fn forum_topic(topic: &str) -> Option<i64> {
    let rest = topic.strip_prefix("inbox.thread/")?;
    rest.splitn(3, '/').nth(2)?.parse().ok()
}

fn str_arg(args: &[Value], index: usize) -> &str {
    args.get(index).and_then(Value::as_str).unwrap_or_default()
}

impl Reader {
    pub(super) fn follow_conversation(&mut self, topic: &str, service: &str, chat: &str) {
        let key = ChatKey {
            service: service.to_string(),
            chat: chat.to_string(),
        };
        let tz = self.tz.clone();
        let conversation = self
            .conversations
            .entry(key.clone())
            .or_insert_with(|| Conversation {
                model: Thread::new(unknown_chat(chat), tz),
                topics: BTreeSet::new(),
                phase: Phase::Waiting,
                pins_at: None,
                viewing_at: None,
            });
        conversation.topics.insert(topic.to_string());
        if let Some(forum) = forum_topic(topic) {
            self.ask(
                service,
                "ViewingTopic",
                vec![chat.into(), forum.into()],
                Tag::Told,
            );
        }
        self.publish_conversation(&key);
        self.open_conversation(&key);
    }

    pub(super) fn open_conversation(&mut self, key: &ChatKey) {
        if !self.connected(&key.service) {
            return;
        }
        let Some(conversation) = self.conversations.get_mut(key) else {
            return;
        };
        if conversation.phase != Phase::Waiting {
            return;
        }
        conversation.phase = Phase::AskedForChat;
        self.ask(
            &key.service,
            "GetChat",
            vec![key.chat.clone().into()],
            Tag::Chat { key: key.clone() },
        );
    }

    pub(super) fn got_chat(&mut self, key: &ChatKey, chat: Option<Map<String, Value>>) {
        let tz = self.tz.clone();
        let account = self
            .daemons
            .get(&key.service)
            .map(|d| d.service.account())
            .unwrap_or_default();
        let Some(conversation) = self.conversations.get_mut(key) else {
            return;
        };
        let chat = chat.filter(|c| !c.is_empty()).unwrap_or_else(|| {
            json!({"id": key.chat, "name": key.chat.split('@').next().unwrap_or(""), "group": key.chat.ends_with("@g.us")})
                .as_object()
                .cloned()
                .unwrap_or_default()
        });
        let mut model = Thread::new(chat, tz);
        model.unfetchable_from(&conversation.model);
        model.account = account;
        conversation.model = model;
        conversation.model.open();
        conversation.phase = Phase::Open;
        self.run_calls(key);
        self.publish_conversation(key);
    }

    pub(super) fn run_calls(&mut self, key: &ChatKey) {
        let Some(conversation) = self.conversations.get_mut(key) else {
            return;
        };
        let calls: Vec<Call> = conversation.model.calls.drain(..).collect();
        let maps_wanted: Vec<(f64, f64)> = calls
            .iter()
            .filter_map(|call| match call {
                Call::MapTiles {
                    latitude,
                    longitude,
                } => Some((*latitude, *longitude)),
                _ => None,
            })
            .collect();
        for call in &calls {
            if let Call::Viewing(attended) = call {
                conversation.viewing_at = attended.then(|| Instant::now() + VIEWING_EVERY);
            }
        }
        for call in calls {
            self.make_call(key, call);
        }
        for (latitude, longitude) in maps_wanted {
            self.want_tiles(latitude, longitude);
        }
    }

    fn make_call(&self, key: &ChatKey, call: Call) {
        let (service, chat) = (key.service.as_str(), key.chat.clone());
        match call {
            Call::Messages {
                serial,
                before,
                kind,
            } => self.ask(
                service,
                "ListMessages",
                vec![chat.into(), before.into(), thread::PAGE.into()],
                Tag::Page {
                    key: key.clone(),
                    serial,
                    kind,
                },
            ),
            Call::Pins { serial } => self.ask(
                service,
                "Pins",
                vec![chat.into()],
                Tag::Pins {
                    key: key.clone(),
                    serial,
                },
            ),
            Call::Media { serial, id, made } => self.ask(
                service,
                "Media",
                vec![chat.into(), id.clone().into()],
                Tag::Media {
                    key: key.clone(),
                    serial,
                    id,
                    made,
                },
            ),
            Call::Viewing(attended) => {
                let on_screen = if attended { chat } else { String::new() };
                self.ask(service, "Viewing", vec![on_screen.into()], Tag::Told);
            }
            Call::MoreHistory => self.ask(service, "MoreHistory", vec![chat.into()], Tag::Told),
            Call::MarkRead => self.ask(service, "MarkRead", vec![chat.into()], Tag::Told),
            Call::MapTiles { .. } => {}
        }
    }

    pub(super) fn publish_conversation(&self, key: &ChatKey) {
        let Some(conversation) = self.conversations.get(key) else {
            return;
        };
        let now = now_s();
        for topic in &conversation.topics {
            if topic.starts_with("inbox.thread/") {
                let rows = if conversation.is_open() {
                    conversation.model.rows(now, &self.maps, forum_topic(topic))
                } else {
                    Vec::new()
                };
                self.ctx.list(topic, rows);
                continue;
            }
            let mut state = conversation.model.state();
            state["calls"] = (look::app_of(&key.service).calls
                && !truthy(conversation.model.chat.get("group")))
            .into();
            if !conversation.is_open() {
                state["loading"] = true.into();
                let waiting = if self.daemons.contains_key(&key.service) {
                    "connecting"
                } else {
                    "service"
                };
                state["waiting"] = waiting.into();
            }
            self.ctx.state(topic, state);
        }
    }

    pub(super) fn conversation_signal(&mut self, service: &str, name: &str, args: &[Value]) {
        match name {
            "Message" | "Deleted" | "Status" | "Activity" | "Presence" | "Progress" => {
                let key = ChatKey {
                    service: service.to_string(),
                    chat: str_arg(args, 0).to_string(),
                };
                self.open_conversation_signal(&key, name, args);
            }
            "History" => self.history_reached(service, str_arg(args, 0)),
            "ChatChanged" => {
                let key = ChatKey {
                    service: service.to_string(),
                    chat: args
                        .first()
                        .and_then(|c| c.get("id"))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                };
                if let Some(conversation) = self.conversations.get_mut(&key).filter(|c| c.is_open())
                {
                    conversation.pins_at = Some(Instant::now() + PINS_WAIT);
                }
            }
            _ => {}
        }
    }

    fn open_conversation_signal(&mut self, key: &ChatKey, name: &str, args: &[Value]) {
        let now = Instant::now();
        let Some(conversation) = self.conversations.get_mut(key).filter(|c| c.is_open()) else {
            return;
        };
        let model = &mut conversation.model;
        match name {
            "Message" => {
                if let Some(message) = args.get(1).and_then(obj) {
                    model.message(message, now);
                }
            }
            "Deleted" => model.deleted(str_arg(args, 1)),
            "Status" => model.status(str_arg(args, 1), look::int(args.get(2))),
            "Progress" => {
                let (done, total) = (look::int(args.get(2)), look::int(args.get(3)));
                if !model.progress(str_arg(args, 1), done, total) {
                    return;
                }
            }
            "Activity" => model
                .about
                .activity(str_arg(args, 1), str_arg(args, 2), now),
            _ => model.about.seen(
                truthy(args.get(1)),
                look::int(args.get(2)),
                now_s(),
                &self.tz,
            ),
        }
        self.run_calls(key);
        self.publish_conversation(key);
    }

    fn history_reached(&mut self, service: &str, chat: &str) {
        let keys: Vec<ChatKey> = self
            .conversations
            .keys()
            .filter(|k| k.service == service)
            .cloned()
            .collect();
        for key in keys {
            let conversation = self
                .conversations
                .get_mut(&key)
                .expect("a listed key is a conversation");
            if conversation.is_open() && conversation.model.history(chat) {
                self.run_calls(&key);
                self.publish_conversation(&key);
            }
        }
    }

    pub(super) fn tick_conversations(&mut self, now: Instant) {
        for key in self.conversation_keys() {
            let conversation = self
                .conversations
                .get_mut(&key)
                .expect("a listed key is a conversation");
            let mut changed = conversation.model.about.lapse(now);
            if conversation.viewing_at.is_some_and(|at| at <= now) {
                conversation.model.calls.push(Call::Viewing(true));
                self.run_calls(&key);
            }
            let conversation = self
                .conversations
                .get_mut(&key)
                .expect("a listed key is a conversation");
            if conversation.pins_at.is_some_and(|at| at <= now) {
                conversation.pins_at = None;
                conversation.model.calls.push(Call::Pins {
                    serial: conversation.model.serial,
                });
                self.run_calls(&key);
                changed = true;
            }
            if changed {
                self.publish_conversation(&key);
            }
        }
    }
}
