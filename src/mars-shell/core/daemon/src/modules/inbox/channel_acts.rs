use serde_json::{Map, Value, json};

use super::Reader;
use super::acting::{Request, flag};
use super::commands::arg;
use super::look::{int, text};
use super::message_acts;
use super::reads::ReadCall;
use crate::mailbox::{Cmd, CmdError};
use crate::util::py;

const BROWSED_MOST: u32 = 100;

fn time_to_come(cmd: &Cmd, now: i64) -> Result<Value, CmdError> {
    cmd.args
        .get("at")
        .and_then(Value::as_i64)
        .filter(|at| *at > now)
        .map(Value::from)
        .ok_or_else(|| CmdError::bad_request("at: a time to come, in unix seconds".into()))
}

fn new_time(cmd: &Cmd) -> Result<Value, CmdError> {
    cmd.args
        .get("at")
        .and_then(Value::as_i64)
        .filter(|at| *at >= 0)
        .map(Value::from)
        .ok_or_else(|| {
            CmdError::bad_request("at: unix seconds, 0 or a past time to send now".into())
        })
}

fn created_channel(cmd: &Cmd) -> Result<Request, CmdError> {
    let name = arg(cmd, "name").trim().to_string();
    if name.is_empty() {
        return Err(CmdError::bad_request("name: the channel needs one".into()));
    }
    let args = vec![
        name.into(),
        flag(cmd, "private").unwrap_or(false).into(),
        arg(cmd, "about").trim().into(),
    ];
    Ok(Request::of_service(cmd, "CreateChannel", args).answered_as("chat"))
}

fn scheduled(cmd: &Cmd, now: i64) -> Result<Request, CmdError> {
    let typed = arg(cmd, "text");
    if typed.trim().is_empty() {
        return Err(CmdError::bad_request("text: nothing to send".into()));
    }
    let at = time_to_come(cmd, now)?;
    let words = message_acts::words_of(&typed, cmd.args.get("mentions"));
    let args = vec![arg(cmd, "parent").into(), words.as_sent.into(), at];
    Ok(Request::about_chat(cmd, "ScheduleSend", args).answered_as("id"))
}

pub(super) fn request(cmd: &Cmd, now: i64) -> Option<Result<Request, CmdError>> {
    let about = |method, more| Ok(Request::about_chat(cmd, method, more));
    Some(match cmd.verb.as_str() {
        "inbox.join" => about("Join", vec![]),
        "inbox.create_channel" => created_channel(cmd),
        "inbox.topic" => about(
            "DescribeGroup",
            vec![arg(cmd, "name").into(), arg(cmd, "topic").into()],
        ),
        "inbox.schedule" => scheduled(cmd, now),
        "inbox.reschedule" => new_time(cmd)
            .map(|at| Request::of_service(cmd, "Reschedule", vec![arg(cmd, "id").into(), at])),
        "inbox.huddle" => about("HuddleLink", vec![]).map(Request::opened_link),
        _ => return None,
    })
}

fn members_line(members: i64) -> String {
    match members {
        0 => String::new(),
        1 => "1 member".into(),
        n => format!("{n} members"),
    }
}

fn browsed_row(chat: &Map<String, Value>) -> Value {
    json!({"chat": text(chat, "id"), "name": text(chat, "name"), "about": text(chat, "about"),
           "members_line": members_line(int(chat.get("members"))),
           "private": text(chat, "kind") == "private"})
}

fn browsed_rows(answer: &Value) -> Value {
    let rows: Vec<Value> = answer
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .map(browsed_row)
        .collect();
    json!({"rows": rows})
}

impl Reader {
    pub(super) fn browse(&self, cmd: Cmd) {
        let service = arg(&cmd, "service");
        let query = py::strip(&arg(&cmd, "query")).to_string();
        let call = ReadCall {
            method: "Browse",
            args: vec![query.into(), BROWSED_MOST.into()],
        };
        self.answer_shaped(cmd.reply, &service, call, |answer| browsed_rows(&answer));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browsed_channels_say_their_members_and_whether_they_are_private() {
        let answer = json!([
            {"id": "C1", "name": "general", "kind": "channel", "about": "Everyone", "members": 12},
            {"id": "G2", "name": "leads", "kind": "private", "members": 1},
            {"id": "C3", "name": "empty", "kind": "channel"}
        ]);
        assert_eq!(
            browsed_rows(&answer)["rows"],
            json!([
                {"chat": "C1", "name": "general", "about": "Everyone", "members_line": "12 members", "private": false},
                {"chat": "G2", "name": "leads", "about": "", "members_line": "1 member", "private": true},
                {"chat": "C3", "name": "empty", "about": "", "members_line": "", "private": false}
            ])
        );
    }
}
