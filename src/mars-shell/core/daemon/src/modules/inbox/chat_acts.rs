use serde_json::Value;

use super::acting::{Request, flag, needed_flag};
use super::commands::arg;
use crate::mailbox::{Cmd, CmdError};

const MUTED_FOR_EVER: i64 = -1;
const UNMUTED: i64 = 0;
const MOST_RGB: u32 = 0xff_ffff;

fn on(cmd: &Cmd) -> Result<Value, CmdError> {
    needed_flag(cmd, "on").map(Value::from)
}

fn muted_until(cmd: &Cmd, now: i64) -> Result<Value, CmdError> {
    let seconds = cmd
        .args
        .get("seconds")
        .and_then(Value::as_i64)
        .ok_or_else(|| {
            CmdError::bad_request("seconds: -1 always, 0 unmuted, or how long".into())
        })?;
    Ok(match seconds {
        s if s < 0 => MUTED_FOR_EVER,
        0 => UNMUTED,
        s => now.saturating_add(s),
    }
    .into())
}

fn expiration(cmd: &Cmd) -> Result<Value, CmdError> {
    cmd.args
        .get("length")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .map(Value::from)
        .ok_or_else(|| CmdError::bad_request("length: seconds, 0 for off".into()))
}

fn background(cmd: &Cmd) -> Result<Value, CmdError> {
    let colour = arg(cmd, "background");
    u32::from_str_radix(colour.trim_start_matches('#'), 16)
        .ok()
        .filter(|rgb| *rgb <= MOST_RGB)
        .map(Value::from)
        .ok_or_else(|| CmdError::bad_request("background: a colour as #rrggbb".into()))
}

fn status_post(cmd: &Cmd) -> Result<Request, CmdError> {
    let path = arg(cmd, "path");
    if !path.is_empty() {
        let caption = arg(cmd, "caption").trim().to_string();
        let args = vec![path.into(), caption.into()];
        return Ok(Request::of_service(cmd, "PostStatusFile", args));
    }
    let words = arg(cmd, "text").trim().to_string();
    if words.is_empty() {
        return Err(CmdError::bad_request(
            "text or path: nothing to post".into(),
        ));
    }
    Ok(Request::of_service(
        cmd,
        "PostStatus",
        vec![words.into(), background(cmd)?],
    ))
}

fn call_request(cmd: &Cmd) -> Option<Result<Request, CmdError>> {
    let of_call = |method, args| Ok(Request::of_service(cmd, method, args));
    let with_on = |method| on(cmd).and_then(|on| of_call(method, vec![on]));
    Some(match cmd.verb.as_str() {
        "inbox.call_start" => {
            let method = if flag(cmd, "video").unwrap_or(false) {
                "StartVideoCall"
            } else {
                "StartCall"
            };
            Ok(Request::about_chat(cmd, method, vec![]))
        }
        "inbox.call_answer" => of_call("Answer", vec![]),
        "inbox.call_hang_up" => of_call("HangUp", vec![]),
        "inbox.call_mute" => with_on("Mute"),
        "inbox.call_camera" => with_on("Camera"),
        "inbox.call_share" => with_on("ShareScreen"),
        "inbox.call_hand" => with_on("RaiseHand"),
        "inbox.call_react" => of_call("CallReact", vec![arg(cmd, "emoji").into()]),
        "inbox.call_add" => of_call("AddToCall", vec![arg(cmd, "chat").into()]),
        _ => return None,
    })
}

pub(super) fn request(cmd: &Cmd, now: i64) -> Option<Result<Request, CmdError>> {
    let about = |method, more| Ok(Request::about_chat(cmd, method, more));
    let flagged = |name: &str, method| {
        needed_flag(cmd, name).and_then(|value| about(method, vec![value.into()]))
    };
    Some(match cmd.verb.as_str() {
        "inbox.pin" => flagged("pinned", "Pin"),
        "inbox.archive" => flagged("archived", "Archive"),
        "inbox.block" => flagged("blocked", "Block"),
        "inbox.mute" => muted_until(cmd, now).and_then(|until| about("MuteChat", vec![until])),
        "inbox.mark_unread" => about("MarkUnread", vec![]),
        "inbox.set_expiration" => {
            expiration(cmd).and_then(|length| about("SetExpiration", vec![length]))
        }
        "inbox.invite_link" => {
            about("InviteLink", vec![false.into()]).map(|r| r.answered_as("link"))
        }
        "inbox.leave" => about("Leave", vec![]),
        "inbox.change_member" => about(
            "ChangeMember",
            vec![arg(cmd, "member").into(), arg(cmd, "to").into()],
        ),
        "inbox.status_post" => status_post(cmd),
        "inbox.account_password" => Ok(Request::of_service(
            cmd,
            "Password",
            vec![arg(cmd, "password").into()],
        )),
        "inbox.account_sign_in" => Ok(Request::of_service(
            cmd,
            "SignIn",
            vec![arg(cmd, "address").into(), arg(cmd, "password").into()],
        )),
        "inbox.account_workspace" => Ok(Request::of_service(
            cmd,
            "ChooseWorkspace",
            vec![arg(cmd, "id").into()],
        )),
        _ => return call_request(cmd),
    })
}
