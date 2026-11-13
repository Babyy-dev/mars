//! Telegram's notifications, as WhatsApp's: one per chat, growing as messages come (the
//! last few lines), gone when the chat is read anywhere. A click opens the chat in the shell.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use log::error;

use super::{APP, Tg};
use crate::notify::{self, Notification, Outcome};
use crate::whatsapp::one_time_code;

const MARK_READ: &str = "mark-read";
const REPLY: &str = "reply";
const DEFAULT: &str = "default";
const COPY: &str = "copy:";
/// Lines of one chat a notification holds; older ones scroll off.
const LINES: usize = 4;

struct Note {
    id: u32,
    lines: Vec<String>,
}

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
        let mut actions: Vec<(String, String)> =
            vec![(DEFAULT.into(), "Open".into()), (REPLY.into(), "Reply".into()), (MARK_READ.into(), "Mark as read".into())];
        // (Telegram's own login codes come as messages: a button copies one)
        if let Some(code) = body.lines().last().and_then(one_time_code) {
            actions.insert(1, (format!("{COPY}{code}"), format!("Copy {code}")));
        }
        let sent = notify::send(Notification {
            app: APP,
            icon: "telegram",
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

pub async fn on_outcome(tg: &Tg, outcome: Outcome) {
    match outcome {
        Outcome::Action(id, key) => {
            let Some(chat) = tg.notes.chat_of(id) else { return };
            match key.as_str() {
                MARK_READ => {
                    if let Err(e) = crate::bus::Backend::mark_read(tg, &chat).await {
                        error!("marking read: {e}");
                    }
                }
                copy if copy.starts_with(COPY) => {
                    let code = copy[COPY.len()..].to_string();
                    let _ = std::process::Command::new("wl-copy").arg("--").arg(code).status();
                }
                REPLY | DEFAULT => {
                    if let Some(bus) = tg.bus.get() {
                        bus.open(&chat).await;
                    }
                }
                _ => {}
            }
        }
        Outcome::Closed(id) => tg.notes.closed(id),
    }
}
