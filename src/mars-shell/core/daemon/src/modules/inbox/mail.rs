use jiff::tz::TimeZone;
use serde_json::{Value, json};

use super::bubble;
use super::look::{int, text};
use super::markup;
use super::thread::Msg;
use crate::modules::vpn::model::truthy;

const YOU: &str = "me";

fn shown_person<'a>(person: &'a str, account: &str) -> &'a str {
    let (name, address) = match person
        .trim()
        .strip_suffix('>')
        .and_then(|p| p.rsplit_once('<'))
    {
        Some((name, address)) => (name.trim(), address.trim()),
        None => ("", person.trim()),
    };
    if !account.is_empty() && address.eq_ignore_ascii_case(account) {
        YOU
    } else if name.is_empty() {
        address
    } else {
        name
    }
}

fn people_line(m: &Msg, key: &str, account: &str) -> String {
    let people: Vec<&str> = m
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|person| shown_person(person, account))
        .collect();
    people.join(", ")
}

fn attachment_row(index: usize, attachment: &Value) -> Value {
    let field = |at: usize| attachment.get(at).and_then(Value::as_str).unwrap_or("");
    let (name, mime) = (field(0), field(1));
    let bytes = attachment.get(2).and_then(Value::as_u64).unwrap_or(0);
    let size = if bytes == 0 {
        String::new()
    } else {
        bubble::size_text(bytes)
    };
    json!({"index": index, "name": name, "size": size, "glyph": bubble::file_glyph(mime, name)})
}

fn attachments(m: &Msg) -> Vec<Value> {
    m.get("attachments")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(index, attachment)| attachment_row(index, attachment))
        .collect()
}

fn rich(m: &Msg, html_key: &str, text_key: &str) -> String {
    match text(m, html_key) {
        "" => markup::linked(text(m, text_key)),
        html => html.to_string(),
    }
}

pub(super) fn mail(m: &Msg, account: &str, tz: &TimeZone) -> Value {
    let address = text(m, "sender");
    let from = Some(text(m, "name"))
        .filter(|name| !name.is_empty())
        .unwrap_or(address);
    json!({"subject": text(m, "title"), "from": from, "address": address,
           "to": people_line(m, "to", account), "cc": people_line(m, "cc", account),
           "when": bubble::moment(int(m.get("ts")), tz), "rich": rich(m, "html", "text"),
           "quote": rich(m, "quote_html", "quote"),
           "attachments": attachments(m), "starred": truthy(m.get("starred")),
           "original": !text(m, "html").is_empty()})
}
