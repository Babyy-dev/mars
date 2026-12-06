use serde_json::{Value, json};

use super::bridge::{self, BridgeError};
use super::chats::ChatKey;
use super::commands::{arg, arg_key};
use super::status::PosterKey;
use super::thread::{self, FetchFor, Fetched, Outgoing, Words};
use super::{Ev, Reader, channel_acts, chat_acts, mail_acts, message_acts, now_s, video_stills};
use crate::mailbox::{Cmd, CmdError, Reply};
use crate::util::send_if_listening;

pub(super) enum Acted {
    Sent { key: ChatKey, mine: Option<String> },
    StatusMuted { poster: PosterKey, muted: bool },
    Fetched(FetchAsked),
    Opened(&'static str),
    Named(&'static str),
    Drafted(&'static str),
    Done,
}

pub(super) struct FetchAsked {
    key: ChatKey,
    id: String,
    made: Option<u64>,
    open: bool,
}

fn fetched_for(cmd: &Cmd) -> FetchFor {
    match arg(cmd, "for").as_str() {
        "copy" => FetchFor::Copying,
        _ => FetchFor::Showing,
    }
}

pub(super) struct Request {
    pub service: String,
    pub method: &'static str,
    pub args: Vec<Value>,
    pub acted: Acted,
}

pub(super) fn flag(cmd: &Cmd, name: &str) -> Option<bool> {
    cmd.args.get(name).and_then(Value::as_bool)
}

pub(super) fn needed_flag(cmd: &Cmd, name: &str) -> Result<bool, CmdError> {
    flag(cmd, name).ok_or_else(|| CmdError::bad_request(format!("{name}: true or false")))
}

impl Request {
    pub(super) fn about_chat(cmd: &Cmd, method: &'static str, more: Vec<Value>) -> Request {
        let key = arg_key(cmd);
        let mut args = vec![Value::from(key.chat)];
        args.extend(more);
        Request {
            service: key.service,
            method,
            args,
            acted: Acted::Done,
        }
    }

    pub(super) fn of_service(cmd: &Cmd, method: &'static str, args: Vec<Value>) -> Request {
        Request {
            service: arg(cmd, "service"),
            method,
            args,
            acted: Acted::Done,
        }
    }

    pub(super) fn answered_as(mut self, name: &'static str) -> Request {
        self.acted = Acted::Named(name);
        self
    }

    pub(super) fn opened(mut self) -> Request {
        self.acted = Acted::Opened("path");
        self
    }

    pub(super) fn opened_link(mut self) -> Request {
        self.acted = Acted::Opened("link");
        self
    }

    pub(super) fn drafted(mut self, name: &'static str) -> Request {
        self.acted = Acted::Drafted(name);
        self
    }
}

impl Reader {
    pub(super) fn act(&mut self, cmd: Cmd) {
        if let Err(refused) = self.ctx.acting() {
            return cmd.reply.err(refused);
        }
        match cmd.verb.as_str() {
            "inbox.drop_unsent" => return self.drop_unsent(cmd),
            "inbox.typing" => return self.typing(cmd),
            "inbox.choose_file" | "inbox.pick_file" => return self.choose_file(cmd),
            "inbox.save_as" => return self.save_as(cmd),
            "inbox.account_add" | "inbox.account_remove" => return self.account(cmd),
            _ => {}
        }
        match self.request_for(&cmd) {
            Ok(request) => self.send_request(request, cmd.reply),
            Err(refusal) => cmd.reply.err(refusal),
        }
    }

    fn request_for(&mut self, cmd: &Cmd) -> Result<Request, CmdError> {
        match cmd.verb.as_str() {
            "inbox.send" => self.send(cmd),
            "inbox.send_file" => self.send_file(cmd),
            "inbox.reply" => self.reply(cmd),
            "inbox.send_again" => self.send_again(cmd),
            "inbox.fetch" => Ok(self.fetch(cmd, fetched_for(cmd))),
            "inbox.cancel_fetch" => Ok(Request::about_chat(
                cmd,
                "CancelMedia",
                vec![arg(cmd, "message").into()],
            )),
            "inbox.view_status" => self.view_status(cmd),
            "inbox.mute_status" => mute_status(cmd),
            "inbox.media" => {
                let method = if flag(cmd, "asked").unwrap_or(true) {
                    "MediaAsked"
                } else {
                    "Media"
                };
                Ok(Request::about_chat(
                    cmd,
                    method,
                    vec![arg(cmd, "message").into()],
                ))
            }
            verb => message_acts::request(cmd)
                .or_else(|| chat_acts::request(cmd, now_s()))
                .or_else(|| channel_acts::request(cmd, now_s()))
                .or_else(|| mail_acts::request(cmd))
                .unwrap_or_else(|| {
                    Err(CmdError::unavailable(format!(
                        "{verb} acts on an account: core doesn't do it yet"
                    )))
                }),
        }
    }

    pub(super) fn send_request(&self, request: Request, reply: Reply) {
        let Some(bus) = self.bus_of(&request.service) else {
            let missing = format!("no inbox service {}", request.service);
            return reply.err(CmdError::not_found(missing));
        };
        let (conn, tx) = (self.conn.clone(), self.tx.clone());
        self.ctx.spawn(async move {
            let Request {
                method,
                args,
                acted,
                ..
            } = request;
            let answer = bridge::call_json(&conn, &bus, method, &args).await;
            send_if_listening(
                &tx,
                Ev::Acted {
                    acted,
                    answer,
                    reply,
                },
            );
        });
    }

    fn send(&mut self, cmd: &Cmd) -> Result<Request, CmdError> {
        let typed = arg(cmd, "text");
        if typed.trim().is_empty() {
            return Err(CmdError::bad_request("text: nothing to send".into()));
        }
        let words = message_acts::words_of(&typed, cmd.args.get("mentions"));
        let key = arg_key(cmd);
        let outgoing = if key.is_replies() {
            Outgoing::Reply {
                in_chat: flag(cmd, "in_chat").unwrap_or(false),
            }
        } else {
            Outgoing::Text {
                preview: flag(cmd, "preview").unwrap_or(true),
            }
        };
        Ok(self.sending(&key, words, &arg(cmd, "reply_to"), outgoing))
    }

    fn reply(&mut self, cmd: &Cmd) -> Result<Request, CmdError> {
        let typed = arg(cmd, "text");
        let files = string_list(cmd, "files")?;
        if typed.trim().is_empty() && files.is_empty() {
            return Err(CmdError::bad_request(
                "text or files: nothing to send".into(),
            ));
        }
        let everyone = flag(cmd, "everyone").unwrap_or(false);
        let words = message_acts::words_of(&typed, None);
        let outgoing = Outgoing::Mail { everyone, files };
        Ok(self.sending(&arg_key(cmd), words, &arg(cmd, "message"), outgoing))
    }

    fn send_file(&mut self, cmd: &Cmd) -> Result<Request, CmdError> {
        let path = arg(cmd, "path");
        if path.is_empty() {
            return Err(CmdError::bad_request("path: nothing to send".into()));
        }
        let words = message_acts::words_of(&arg(cmd, "text"), cmd.args.get("mentions"));
        let key = arg_key(cmd);
        let outgoing = if key.is_replies() {
            Outgoing::ReplyFile {
                path,
                in_chat: flag(cmd, "in_chat").unwrap_or(false),
            }
        } else {
            Outgoing::File { path }
        };
        Ok(self.sending(&key, words, "", outgoing))
    }

    fn sending(
        &mut self,
        key: &ChatKey,
        words: Words,
        reply_to: &str,
        outgoing: Outgoing,
    ) -> Request {
        self.typing_ended(key);
        let mine = self
            .conversations
            .get_mut(key)
            .filter(|c| c.is_open())
            .and_then(|c| c.model.expect(&words, reply_to, &outgoing, now_s()));
        if let Some(sending) = &mine {
            self.publish_conversation(key);
            self.first_frame_for(key, sending, &outgoing);
        }
        let chat = Value::from(key.chat.clone());
        let (method, args) = match outgoing {
            Outgoing::Text { preview } => (
                "SendText",
                vec![chat, words.as_sent.into(), reply_to.into(), preview.into()],
            ),
            Outgoing::Reply { in_chat } => (
                "SendReply",
                vec![
                    chat,
                    key.parent.clone().into(),
                    words.as_sent.into(),
                    in_chat.into(),
                ],
            ),
            Outgoing::File { path } => ("SendFile", vec![chat, path.into(), words.as_sent.into()]),
            Outgoing::ReplyFile { path, in_chat } => (
                "SendReplyFile",
                vec![
                    chat,
                    key.parent.clone().into(),
                    path.into(),
                    words.as_sent.into(),
                    in_chat.into(),
                ],
            ),
            Outgoing::Mail { everyone, files } => (
                "Reply",
                vec![
                    chat,
                    reply_to.into(),
                    words.as_sent.into(),
                    everyone.into(),
                    files.into(),
                ],
            ),
        };
        Request {
            service: key.service.clone(),
            method,
            args,
            acted: Acted::Sent {
                key: key.clone(),
                mine,
            },
        }
    }

    fn first_frame_for(&self, key: &ChatKey, sending: &str, outgoing: &Outgoing) {
        let (Outgoing::File { path } | Outgoing::ReplyFile { path, .. }) = outgoing else {
            return;
        };
        if thread::file_kind(path) != "video" {
            return;
        }
        let (tx, key, sending, video) = (
            self.tx.clone(),
            key.clone(),
            sending.to_string(),
            path.clone(),
        );
        self.ctx.spawn(async move {
            if let Some(still) = video_stills::first_frame(&video).await {
                send_if_listening(
                    &tx,
                    Ev::FirstFrame {
                        key,
                        sending,
                        still,
                    },
                );
            }
        });
    }

    pub(super) fn first_frame_made(&mut self, key: &ChatKey, sending: &str, still: &str) {
        let shown = self
            .conversations
            .get_mut(key)
            .is_some_and(|c| c.model.first_frame_made(sending, still));
        if shown {
            self.publish_conversation(key);
        }
    }

    fn send_again(&mut self, cmd: &Cmd) -> Result<Request, CmdError> {
        let key = arg_key(cmd);
        let id = arg(cmd, "message");
        let unsent = self
            .conversations
            .get_mut(&key)
            .and_then(|c| {
                let unsent = c.model.unsent(&id)?;
                c.model.drop_unsent(&id);
                Some(unsent)
            })
            .ok_or_else(|| CmdError::not_found(format!("no unsent message {id}")))?;
        Ok(self.sending(&key, unsent.words, &unsent.reply, unsent.outgoing))
    }

    fn drop_unsent(&mut self, cmd: Cmd) {
        let key = arg_key(&cmd);
        let id = arg(&cmd, "message");
        let dropped = self
            .conversations
            .get_mut(&key)
            .is_some_and(|c| c.model.drop_unsent(&id));
        if !dropped {
            return cmd
                .reply
                .err(CmdError::not_found(format!("no unsent message {id}")));
        }
        self.publish_conversation(&key);
        cmd.reply.ok(json!({}));
    }

    pub(super) fn fetch(&mut self, cmd: &Cmd, asked_for: FetchFor) -> Request {
        let key = arg_key(cmd);
        let id = arg(cmd, "message");
        let made = self
            .conversations
            .get_mut(&key)
            .filter(|c| c.is_open())
            .and_then(|c| c.model.fetch_asked(&id, asked_for));
        if made.is_some() {
            self.publish_conversation(&key);
        }
        Request {
            service: key.service.clone(),
            method: "MediaAsked",
            args: vec![key.chat.clone().into(), id.clone().into()],
            acted: Acted::Fetched(FetchAsked {
                key,
                id,
                made,
                open: flag(cmd, "open").unwrap_or(false),
            }),
        }
    }

    fn view_status(&self, cmd: &Cmd) -> Result<Request, CmdError> {
        let (service, id) = (arg(cmd, "service"), arg(cmd, "id"));
        if !self.book.unseen_post_of_theirs(&service, &id) {
            return Err(CmdError::not_found(format!(
                "no unseen post {id} of someone else's on {service}"
            )));
        }
        Ok(Request {
            service,
            method: "ViewStatus",
            args: vec![id.into()],
            acted: Acted::Done,
        })
    }

    pub(super) fn acted(&mut self, acted: Acted, answer: Result<Value, BridgeError>, reply: Reply) {
        let mut answered_as = "result";
        match acted {
            Acted::Sent { key, mine } => {
                if let (Err(why), Some(mine)) = (&answer, &mine) {
                    let detail = json!({"message": mine});
                    self.sent(&key, Some(mine), &answer);
                    return reply.err(CmdError::new("failed", why.to_string()).with_detail(detail));
                }
                self.sent(&key, mine.as_deref(), &answer);
            }
            Acted::StatusMuted { poster, muted } => {
                if answer.is_ok() {
                    self.book.mute(poster, muted);
                    self.publish_status();
                }
            }
            Acted::Fetched(asked) => {
                answered_as = "path";
                self.fetch_answered(&asked, &answer);
                if answer.as_ref().is_err_and(BridgeError::is_fetch_stopped) {
                    return reply.err(CmdError::canceled("the download was stopped".into()));
                }
            }
            Acted::Opened(name) => {
                answered_as = name;
                if let Ok(Value::String(path)) = &answer {
                    self.open_file(path);
                }
            }
            Acted::Named(name) => answered_as = name,
            Acted::Drafted(name) => {
                answered_as = name;
                if let Err(why) = &answer {
                    log::info!("inbox: a draft change didn't reach the account: {why}");
                }
            }
            Acted::Done => {}
        }
        match answer {
            Ok(result) => reply.ok(json!({answered_as: result})),
            Err(why) => reply.err(CmdError::new("failed", why.to_string())),
        }
    }

    fn fetch_answered(&mut self, asked: &FetchAsked, answer: &Result<Value, BridgeError>) {
        let FetchAsked {
            key,
            id,
            made,
            open,
        } = asked;
        let made = *made;
        let path = answer.as_ref().ok().and_then(Value::as_str).unwrap_or("");
        let fetched = match (made, self.conversations.get_mut(key)) {
            (Some(made), Some(conversation)) => conversation.model.fetch_answered(id, made, path),
            _ if path.is_empty() => Fetched::Kept,
            _ => Fetched::ToOpen,
        };
        if made.is_some() {
            self.run_calls(key);
            self.publish_conversation(key);
        }
        if *open && fetched == Fetched::ToOpen {
            self.open_file(path);
        }
    }

    fn open_file(&self, path: &str) {
        self.ctx
            .hub
            .tell("spawn", "spawn.open", json!({"uri": path}));
    }

    fn sent(&mut self, key: &ChatKey, mine: Option<&str>, answer: &Result<Value, BridgeError>) {
        let Some(mine) = mine else {
            return;
        };
        let Some(conversation) = self.conversations.get_mut(key) else {
            return;
        };
        match answer {
            Ok(Value::String(message_id)) => conversation.model.sent_as(mine, message_id),
            Ok(_) => {}
            Err(_) => conversation.model.not_sent(mine),
        }
        self.publish_conversation(key);
    }
}

pub(super) fn string_list(cmd: &Cmd, name: &str) -> Result<Vec<String>, CmdError> {
    let Some(given) = cmd.args.get(name) else {
        return Ok(Vec::new());
    };
    given
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .map(|item| item.as_str().map(String::from))
                .collect()
        })
        .ok_or_else(|| CmdError::bad_request(format!("{name}: a list of strings")))
}

fn mute_status(cmd: &Cmd) -> Result<Request, CmdError> {
    let muted = needed_flag(cmd, "muted")?;
    let poster = PosterKey {
        service: arg(cmd, "service"),
        sender: arg(cmd, "sender"),
    };
    Ok(Request {
        service: poster.service.clone(),
        method: "MuteStatus",
        args: vec![poster.sender.clone().into(), muted.into()],
        acted: Acted::StatusMuted { poster, muted },
    })
}
