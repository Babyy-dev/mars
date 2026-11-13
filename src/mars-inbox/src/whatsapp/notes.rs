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
        let sent = notify::send(Notification {
            app: APP,
            icon: "whatsapp",
            title,
            body: &body,
            image: picture,
            actions: &[(DEFAULT, "Open"), (REPLY, "Reply"), (MARK_READ, "Mark as read")],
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
