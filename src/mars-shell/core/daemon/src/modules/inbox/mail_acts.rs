use super::acting::{Request, flag, needed_flag, string_list};
use super::commands::arg;
use super::look;
use crate::mailbox::{Cmd, CmdError};

const MAIL_VERBS: [&str; 6] = [
    "inbox.label",
    "inbox.draft",
    "inbox.save_draft",
    "inbox.drop_draft",
    "inbox.compose",
    "inbox.people",
];

pub(super) fn refused_unless_mail(cmd: &Cmd) -> Result<(), CmdError> {
    let service = arg(cmd, "service");
    if !MAIL_VERBS.contains(&cmd.verb.as_str()) || look::app_of(&service).is_mail() {
        return Ok(());
    }
    let app = look::app_name(&service);
    Err(CmdError::unavailable(format!("{app} can't")))
}

pub(super) fn request(cmd: &Cmd) -> Option<Result<Request, CmdError>> {
    Some(match cmd.verb.as_str() {
        "inbox.label" => needed_flag(cmd, "on").map(|on| {
            let label = arg(cmd, "label").into();
            Request::about_chat(cmd, "Label", vec![label, on.into()])
        }),
        "inbox.save_draft" => saved_draft(cmd),
        "inbox.drop_draft" => Ok(Request::about_chat(cmd, "DropDraft", vec![]).drafted("result")),
        "inbox.compose" => composed(cmd),
        _ => return None,
    })
}

fn saved_draft(cmd: &Cmd) -> Result<Request, CmdError> {
    let args = vec![
        arg(cmd, "message").into(),
        flag(cmd, "everyone").unwrap_or(false).into(),
        string_list(cmd, "to")?.into(),
        string_list(cmd, "cc")?.into(),
        string_list(cmd, "bcc")?.into(),
        arg(cmd, "subject").into(),
        arg(cmd, "text").into(),
        string_list(cmd, "files")?.into(),
    ];
    Ok(Request::about_chat(cmd, "SaveDraft", args).drafted("chat"))
}

fn composed(cmd: &Cmd) -> Result<Request, CmdError> {
    let (to, cc, bcc) = (
        string_list(cmd, "to")?,
        string_list(cmd, "cc")?,
        string_list(cmd, "bcc")?,
    );
    if to.is_empty() && cc.is_empty() && bcc.is_empty() {
        return Err(CmdError::bad_request(
            "to, cc or bcc: nobody to send it to".into(),
        ));
    }
    let args = vec![
        to.into(),
        cc.into(),
        bcc.into(),
        arg(cmd, "subject").into(),
        arg(cmd, "text").into(),
        string_list(cmd, "files")?.into(),
        arg(cmd, "chat").into(),
    ];
    Ok(Request::of_service(cmd, "Compose", args).answered_as("chat"))
}
