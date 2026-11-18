use serde_json::Value;

use super::acting::{Request, flag, needed_flag};
use super::commands::arg;
use super::look;
use super::status::STATUS_CHAT;
use super::thread::Words;
use crate::mailbox::{Cmd, CmdError};

const PIN_LENGTHS: [(&str, u32); 4] = [
    ("", 0),
    ("day", 86_400),
    ("week", 7 * 86_400),
    ("month", 30 * 86_400),
];
const EVERYONE: &str = "all";

struct Mention {
    name: String,
    digits: String,
}

fn mentions_of(given: Option<&Value>) -> Vec<Mention> {
    given
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|mention| {
            let name = mention
                .get("name")?
                .as_str()?
                .trim_start_matches("~\u{202f}");
            let id = mention.get("id")?.as_str()?;
            let digits = id.split('@').next().unwrap_or("");
            let named = !name.is_empty() && !digits.is_empty() && id != EVERYONE;
            named.then(|| Mention {
                name: name.to_string(),
                digits: digits.to_string(),
            })
        })
        .collect()
}

fn with_named_replaced(text: &str, name: &str, digits: &str) -> String {
    let wanted = format!("@{name}");
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(&wanted) {
        let after = &rest[at + wanted.len()..];
        out.push_str(&rest[..at]);
        if after.chars().next().is_some_and(look::word) {
            out.push_str(&wanted);
        } else {
            out.push('@');
            out.push_str(digits);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

pub(super) fn words_of(typed: &str, given: Option<&Value>) -> Words {
    let mentions = mentions_of(given);
    let mut longest_first: Vec<&Mention> = mentions.iter().collect();
    longest_first.sort_by_key(|m| std::cmp::Reverse(m.name.chars().count()));
    let mut as_sent = typed.to_string();
    for mention in longest_first {
        as_sent = with_named_replaced(&as_sent, &mention.name, &mention.digits);
    }
    let named = mentions
        .iter()
        .filter(|m| typed.contains(&format!("@{}", m.name)))
        .map(|m| m.name.clone())
        .collect();
    Words {
        shown: typed.to_string(),
        as_sent,
        mentions: named,
    }
}

fn message(cmd: &Cmd) -> Value {
    arg(cmd, "message").into()
}

fn strings(cmd: &Cmd, name: &str) -> Result<Value, CmdError> {
    let all_strings = cmd
        .args
        .get(name)
        .and_then(Value::as_array)
        .is_some_and(|items| items.iter().all(Value::is_string));
    if !all_strings {
        return Err(CmdError::bad_request(format!("{name}: a list of strings")));
    }
    Ok(cmd.args[name].clone())
}

fn whole(cmd: &Cmd, name: &str) -> Result<Value, CmdError> {
    cmd.args
        .get(name)
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .map(Value::from)
        .ok_or_else(|| CmdError::bad_request(format!("{name}: a whole number")))
}

fn number(cmd: &Cmd, name: &str) -> Result<Value, CmdError> {
    cmd.args
        .get(name)
        .and_then(Value::as_f64)
        .map(Value::from)
        .ok_or_else(|| CmdError::bad_request(format!("{name}: a number")))
}

fn pin_seconds(cmd: &Cmd) -> Result<Value, CmdError> {
    let length = arg(cmd, "length");
    PIN_LENGTHS
        .iter()
        .find(|(name, _)| *name == length)
        .map(|(_, seconds)| Value::from(*seconds))
        .ok_or_else(|| CmdError::bad_request("length: day, week, month or \"\"".into()))
}

fn deleted(cmd: &Cmd) -> Result<Request, CmdError> {
    if arg(cmd, "chat") == STATUS_CHAT {
        return Ok(Request::of_service(cmd, "DeleteStatus", vec![message(cmd)]));
    }
    let everyone = needed_flag(cmd, "everyone")?;
    Ok(Request::about_chat(
        cmd,
        "Delete",
        vec![message(cmd), everyone.into()],
    ))
}

fn sent_words(cmd: &Cmd, name: &str) -> Value {
    words_of(&arg(cmd, name), cmd.args.get("mentions"))
        .as_sent
        .into()
}

fn sent_file(cmd: &Cmd) -> Request {
    let (path, words) = (arg(cmd, "path").into(), sent_words(cmd, "text"));
    let parent = arg(cmd, "parent");
    if parent.is_empty() {
        return Request::about_chat(cmd, "SendFile", vec![path, words]);
    }
    let in_chat = flag(cmd, "in_chat").unwrap_or(false);
    Request::about_chat(
        cmd,
        "SendReplyFile",
        vec![parent.into(), path, words, in_chat.into()],
    )
}

pub(super) fn request(cmd: &Cmd) -> Option<Result<Request, CmdError>> {
    let about = |method, more| Ok(Request::about_chat(cmd, method, more));
    Some(match cmd.verb.as_str() {
        "inbox.mark_read" => about("MarkRead", vec![]),
        "inbox.react" => about("React", vec![message(cmd), arg(cmd, "emoji").into()]),
        "inbox.edit" => about("Edit", vec![message(cmd), sent_words(cmd, "text")]),
        "inbox.delete" => deleted(cmd),
        "inbox.forward" => about("Forward", vec![message(cmd), arg(cmd, "to").into()]),
        "inbox.star" => needed_flag(cmd, "starred")
            .and_then(|starred| about("Star", vec![message(cmd), starred.into()])),
        "inbox.pin_message" => {
            pin_seconds(cmd).and_then(|seconds| about("PinMessage", vec![message(cmd), seconds]))
        }
        "inbox.vote" => {
            strings(cmd, "options").and_then(|options| about("Vote", vec![message(cmd), options]))
        }
        "inbox.press" => whole(cmd, "row")
            .and_then(|row| Ok((row, whole(cmd, "column")?)))
            .and_then(|(row, column)| about("Press", vec![message(cmd), row, column]))
            .map(|request| request.answered_as("answer")),
        "inbox.played" => about("Played", vec![message(cmd)]),
        "inbox.attachment" => whole(cmd, "index")
            .and_then(|index| about("Attachment", vec![message(cmd), index]))
            .map(Request::opened),
        "inbox.original" => about("Original", vec![message(cmd)]).map(Request::opened),
        "inbox.record" if !arg(cmd, "parent").is_empty() => Err(CmdError::unavailable(
            "recording a reply isn't there yet".into(),
        )),
        "inbox.record" => about("Record", vec![]),
        "inbox.stop_recording" => needed_flag(cmd, "send")
            .map(|send| Request::of_service(cmd, "StopRecording", vec![send.into()])),
        "inbox.send_file" => Ok(sent_file(cmd)),
        "inbox.follow" => needed_flag(cmd, "on")
            .and_then(|on| about("Follow", vec![arg(cmd, "parent").into(), on.into()])),
        "inbox.send_poll" => strings(cmd, "options").and_then(|options| {
            let question = arg(cmd, "question").into();
            about(
                "SendPoll",
                vec![question, options, whole(cmd, "selectable")?],
            )
        }),
        "inbox.send_contact" => about("SendContact", vec![arg(cmd, "person").into()]),
        "inbox.send_place" => number(cmd, "latitude")
            .and_then(|latitude| Ok((latitude, number(cmd, "longitude")?)))
            .and_then(|(latitude, longitude)| {
                let (name, address) = (arg(cmd, "name").into(), arg(cmd, "address").into());
                about("SendPlace", vec![latitude, longitude, name, address])
            }),
        _ => return None,
    })
}
