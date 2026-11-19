use serde_json::{Value, json};

use super::chats::ChatKey;
use super::conversations::{conversation_key, forum_topic};
use super::thread::Call;
use super::{Reader, Tag, bridge, chat_marks, mail_acts, me, pause_ask};
use crate::mailbox::{Cmd, CmdError};

pub(super) fn arg(cmd: &Cmd, name: &str) -> String {
    cmd.args
        .get(name)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

pub(super) fn arg_key(cmd: &Cmd) -> ChatKey {
    ChatKey {
        service: arg(cmd, "service"),
        chat: arg(cmd, "chat"),
        parent: arg(cmd, "parent"),
    }
}

const ACCOUNTS: &str = "inbox.accounts";

fn not_followed() -> CmdError {
    CmdError::not_found("no such conversation is followed".into())
}

impl Reader {
    pub(super) fn command(&mut self, cmd: Cmd) {
        if let Err(refusal) = mail_acts::refused_unless_mail(&cmd) {
            return cmd.reply.err(refusal);
        }
        match cmd.verb.as_str() {
            "topic.open" => self.open_topic(&cmd),
            "topic.close" => self.close_topic(&arg(&cmd, "topic")),
            "inbox.more" => self.more(cmd),
            "inbox.reload" => self.reload(cmd),
            "inbox.attend" => self.attend(cmd),
            "inbox.call_method" => self.call_method(cmd),
            "inbox.search" | "inbox.message_info" | "inbox.starred" | "inbox.chat_info"
            | "inbox.draft" | "inbox.people" => self.read_verb(cmd),
            "inbox.place_search" => self.place_search(cmd),
            "inbox.browse" => self.browse(cmd),
            "inbox.show_in_all" => self.show_in_all(cmd),
            "inbox.order" => self.reorder(cmd),
            "inbox.set_presence" | "inbox.pause" | "inbox.set_status" => self.set_own(cmd),
            "inbox.pause_answer" => self.pause_answer(cmd),
            pause_ask::ANSWERED_BY_TOAST => self.pause_toast(cmd),
            verb if verb.starts_with("inbox.") => self.act(cmd),
            other => {
                let refusal = CmdError::unknown(format!("no command {other}"));
                cmd.reply.err(refusal);
            }
        }
    }

    fn open_topic(&mut self, cmd: &Cmd) {
        let topic = arg(cmd, "topic");
        let args: Vec<String> = cmd
            .args
            .get("args")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        if topic.starts_with("inbox.chats/") {
            self.open_view(&topic, &args);
        } else if chat_marks::is_chat_marks(&topic) {
            self.follow_chat_marks(&topic, &args);
        } else if let Some(service) = me::me_topic_service(&topic) {
            let service = service.to_string();
            self.follow_me(&topic, &service);
        } else if let (true, [service]) = (topic.starts_with("inbox.folders/"), &args[..]) {
            self.ctx.list(&topic, Vec::new());
            self.folder_topics.insert(topic.clone(), service.clone());
            self.ask_folders(&topic, service);
        } else if let Some(key) = conversation_key(&topic, &args) {
            self.follow_conversation(&topic, &key);
        } else if topic.starts_with("inbox.thread/") || topic.starts_with("inbox.replies/") {
            self.ctx.list(&topic, Vec::new());
        } else {
            self.ctx
                .state(&topic, json!({"loading": false, "waiting": "bad topic"}));
        }
    }

    fn close_topic(&mut self, topic: &str) {
        self.views.remove(topic);
        self.folder_topics.remove(topic);
        self.leave_me(topic);
        self.leave_forum_topic(topic);
        let mut closed = Vec::new();
        self.conversations.retain(|key, conversation| {
            conversation.topics.remove(topic);
            let kept = !conversation.topics.is_empty();
            if !kept && conversation.is_open() {
                closed.push(key.clone());
            }
            kept
        });
        self.leave_chat_marks(topic);
        for key in closed {
            let still_on_screen = self
                .conversations
                .iter()
                .find(|(other, c)| {
                    other.service == key.service
                        && other.is_replies() == key.is_replies()
                        && c.viewing_at.is_some()
                })
                .map(|(other, _)| other.clone());
            match still_on_screen {
                Some(other) if other.is_replies() => {
                    let args = vec![other.chat.into(), other.parent.into()];
                    self.ask(&key.service, "ViewingReplies", args, Tag::Told);
                }
                Some(_) => {}
                None if key.is_replies() => self.tell_no_replies_viewed(&key.service),
                None => self.ask(&key.service, "Viewing", vec!["".into()], Tag::Told),
            }
        }
    }

    fn ask_folders(&self, topic: &str, service: &str) {
        let tag = Tag::Folders {
            topic: topic.to_string(),
            service: service.to_string(),
        };
        self.ask(service, "Folders", vec![], tag);
    }

    pub(super) fn ask_folders_again(&self, service: &str) {
        for (topic, of) in &self.folder_topics {
            if of == service {
                self.ask_folders(topic, service);
            }
        }
    }

    fn leave_forum_topic(&self, topic: &str) {
        if forum_topic(topic).is_none() {
            return;
        }
        let Some((key, conversation)) = self
            .conversations
            .iter()
            .find(|(_, c)| c.topics.contains(topic))
        else {
            return;
        };
        let another = conversation
            .topics
            .iter()
            .any(|t| t != topic && forum_topic(t).is_some());
        if !another {
            let args = vec![key.chat.clone().into(), 0.into()];
            self.ask(&key.service, "ViewingTopic", args, Tag::Told);
        }
    }

    fn more(&mut self, cmd: Cmd) {
        let key = arg_key(&cmd);
        let asked = self
            .conversations
            .get_mut(&key)
            .filter(|c| c.is_open())
            .map(|c| c.model.older());
        let Some(asked) = asked else {
            return cmd.reply.err(not_followed());
        };
        self.run_calls(&key);
        self.publish_conversation(&key);
        cmd.reply.ok(json!({"asked": asked}));
    }

    fn reload(&mut self, cmd: Cmd) {
        let topic = arg(&cmd, "topic");
        if topic == ACCOUNTS {
            self.ask_workspaces_again();
            return cmd.reply.ok(json!({}));
        }
        if !self.views.contains_key(&topic) {
            return cmd
                .reply
                .err(CmdError::not_found(format!("{topic} isn't followed")));
        }
        self.load(&topic);
        cmd.reply.ok(json!({}));
    }

    fn attend(&mut self, cmd: Cmd) {
        let key = arg_key(&cmd);
        let flag = |name: &str| cmd.args.get(name).and_then(Value::as_bool);
        let Some(conversation) = self.conversations.get_mut(&key) else {
            return cmd.reply.err(not_followed());
        };
        let open = conversation.is_open();
        let model = &mut conversation.model;
        let was_attended = model.viewer.attended;
        model.viewer.attended = flag("attended").unwrap_or(was_attended);
        model.viewer.at_bottom = flag("bottom").unwrap_or(model.viewer.at_bottom);
        if open {
            if model.viewer.attended != was_attended {
                model.calls.push(Call::Viewing(model.viewer.attended));
            }
            model.read();
        }
        self.run_calls(&key);
        cmd.reply.ok(json!({}));
    }

    fn call_method(&self, cmd: Cmd) {
        let (service, method) = (arg(&cmd, "service"), arg(&cmd, "method"));
        let args: Vec<Value> = cmd
            .args
            .get("args")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if let Err(e) = bridge::gate(&method, self.ctx.acting()) {
            return cmd.reply.err(e);
        }
        let Some(bus) = self.bus_of(&service) else {
            return cmd
                .reply
                .err(CmdError::not_found(format!("no inbox service {service}")));
        };
        let conn = self.conn.clone();
        self.ctx.spawn(async move {
            match bridge::call_json(&conn, &bus, &method, &args).await {
                Ok(v) => cmd.reply.ok(json!({"result": v})),
                Err(msg) => cmd.reply.err(CmdError::new("failed", msg.to_string())),
            }
        });
    }
}
