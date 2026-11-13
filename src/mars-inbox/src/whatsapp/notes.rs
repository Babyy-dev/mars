//! WhatsApp's notifications: one per chat, growing as messages come (the last few lines),
//! gone when the chat is read anywhere. A click opens the chat in the shell.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use log::error;

use super::{APP, Wa};
use crate::bus::Backend;
use crate::notify::{self, Notification, Outcome};

const MARK_READ: &str = "mark-read";
const REPLY: &str = "reply";
const DEFAULT: &str = "default";
const COPY: &str = "copy:";

/// A one-time code in a message ("Your OTP is 482913", "123-456 is your code"): its digits.
/// Only where the words say it's a code; amounts and years aren't.
pub fn one_time_code(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    // ("pin" only as PIN: a location pin, a pinned message aren't codes)
    const WORDS: [&str; 12] = ["otp", "code", "passcode", "password", "verification", "verify", "one-time",
                               "one time", "2fa", "login", "sign in", "sign-in"];
    let pin = text.match_indices("PIN").any(|(at, _)| {
        !text[..at].chars().next_back().is_some_and(char::is_alphanumeric)
            && !text[at + 3..].chars().next().is_some_and(char::is_alphanumeric)
    });
    let worded = pin || WORDS.iter().any(|w| {
        lower.match_indices(w).any(|(at, _)| {
            let before = lower[..at].chars().next_back();
            let after = lower[at + w.len()..].chars().next();
            !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
        })
    });
    if !worded {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        // (a number's part after its point or comma isn't one: 28.6129, 1,250)
        let joined = i > 1 && matches!(chars[i - 1], '.' | ',') && chars[i - 2].is_ascii_digit();
        if !chars[i].is_ascii_digit() || (i > 0 && chars[i - 1].is_alphanumeric()) || joined {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
        let mut digits: String = chars[start..i].iter().collect();
        // "123 456" and "123-456": one code
        if digits.len() == 3
            && i + 3 < chars.len()
            && (chars[i] == ' ' || chars[i] == '-')
            && chars[i + 1..].iter().take(3).filter(|c| c.is_ascii_digit()).count() == 3
            && !chars.get(i + 4).is_some_and(|c| c.is_alphanumeric())
        {
            digits.extend(&chars[i + 1..i + 4]);
            i += 4;
        }
        let decimal = matches!(chars.get(i), Some('.' | ',')) && chars.get(i + 1).is_some_and(char::is_ascii_digit);
        if chars.get(i).is_some_and(|c| c.is_alphanumeric()) || decimal || !(4..=8).contains(&digits.len()) {
            continue;
        }
        let before: String = chars[start.saturating_sub(5)..start].iter().collect::<String>().to_lowercase();
        let money = ["₹", "rs", "rs.", "inr", "$", "€", "£"].iter().any(|m| before.trim_end().ends_with(m));
        let year = digits.len() == 4 && (digits.starts_with("19") || digits.starts_with("20"));
        if !money && !year {
            return Some(digits);
        }
    }
    None
}
/// Lines of one chat a notification holds; older ones scroll off.
const LINES: usize = 4;

struct Note {
    id: u32,
    lines: Vec<String>,
}

/// The notifications on screen (or in the center), by chat.
#[derive(Default)]
pub struct Notes {
    by_chat: Mutex<HashMap<String, Note>>,
}

impl Notes {
    /// Shows `line` for `chat`, on top of what its notification already says.
    pub async fn show(&self, chat: &str, title: &str, line: String, picture: Option<&Path>) {
        let (replaces, body) = {
            let mut notes = self.by_chat.lock().unwrap();
            let note = notes.entry(chat.to_string()).or_insert(Note { id: 0, lines: Vec::new() });
            note.lines.push(line);
            if note.lines.len() > LINES {
                let extra = note.lines.len() - LINES;
                note.lines.drain(..extra);
            }
            (note.id, note.lines.join("\n"))
        };
        // a one-time code in what just came: a button copies it (the newest line's)
        let mut actions: Vec<(String, String)> =
            vec![(DEFAULT.into(), "Open".into()), (REPLY.into(), "Reply".into()), (MARK_READ.into(), "Mark as read".into())];
        if let Some(code) = body.lines().last().and_then(one_time_code) {
            actions.insert(1, (format!("{COPY}{code}"), format!("Copy {code}")));
        }
        let sent = notify::send(Notification {
            app: APP,
            icon: "whatsapp",
            title,
            body: &body,
            image: picture,
            actions: &actions.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect::<Vec<_>>(),
            replaces,
            category: "im.received",
            ..Default::default()
        })
        .await;
        match sent {
            Ok(id) => {
                if let Some(note) = self.by_chat.lock().unwrap().get_mut(chat) {
                    note.id = id;
                }
            }
            Err(e) => error!("notification: {e}"),
        }
    }

    /// The chat was read or answered: its notification has nothing left to say.
    pub async fn forget(&self, chat: &str) {
        let note = self.by_chat.lock().unwrap().remove(chat);
        if let Some(note) = note
            && note.id != 0
        {
            notify::close(note.id).await;
        }
    }

    fn chat_of(&self, id: u32) -> Option<String> {
        let notes = self.by_chat.lock().unwrap();
        notes.iter().find(|(_, note)| note.id == id).map(|(chat, _)| chat.clone())
    }

    fn closed(&self, id: u32) {
        self.by_chat.lock().unwrap().retain(|_, note| note.id != id);
    }
}

pub async fn on_outcome(wa: &Wa, outcome: Outcome) {
    match outcome {
        Outcome::Action(id, key) => {
            if let Some(button) = wa.calls.button(id, &key) {
                let Ok(wa) = wa.arc() else { return };
                let done = match button {
                    "answer" => super::calls::answer(&wa).await,
                    _ => super::calls::hang_up(&wa).await,
                };
                if let Err(e) = done {
                    error!("call: {e}");
                }
                return;
            }
            let Some(chat) = wa.notes.chat_of(id) else { return };
            match key.as_str() {
                MARK_READ => {
                    if let Err(e) = wa.mark_read(&chat).await {
                        error!("marking read: {e}");
                    }
                }
                copy if copy.starts_with(COPY) => {
                    let code = copy[COPY.len()..].to_string();
                    let _ = std::process::Command::new("wl-copy").arg("--").arg(code).status();
                }
                REPLY | DEFAULT => {
                    if let Some(bus) = wa.bus() {
                        bus.open(&chat).await;
                    }
                }
                _ => {}
            }
        }
        Outcome::Closed(id) => wa.notes.closed(id),
    }
}

#[cfg(test)]
mod tests {
    use super::one_time_code;

    #[test]
    fn codes() {
        assert_eq!(one_time_code("Your OTP is 482913. Do not share it.").as_deref(), Some("482913"));
        assert_eq!(one_time_code("Use code 123-456 to sign in").as_deref(), Some("123456"));
        assert_eq!(one_time_code("123456 is your verification code").as_deref(), Some("123456"));
        assert_eq!(one_time_code("Rs 5000 paid. OTP 7781 for txn").as_deref(), Some("7781"));
        assert_eq!(one_time_code("Meeting in 2026 about the code"), None);
        assert_eq!(one_time_code("call me at 9876543210"), None);
        assert_eq!(one_time_code("pinned 482913 opinion"), None);
        assert_eq!(one_time_code("a location pin for India Gate (28.6129, 77.2295)"), None);
        assert_eq!(one_time_code("Your PIN is 4821").as_deref(), Some("4821"));
        assert_eq!(one_time_code("code: total 1,25000.50 due"), None);
    }
}
