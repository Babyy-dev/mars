//! What a service knows, on disk: its chats, their messages, and people's names. The
//! daemon keeps the connection; history lives here, so nothing has to stay in memory to be
//! shown later.

#[macro_use]
mod names;
mod account;
mod addresses;
mod chat_list;
mod chats;
mod history;
mod messages;
mod replies;
mod responses;
mod schema;
#[cfg(test)]
mod tests;
mod text;
mod types;

use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use rusqlite::Connection;

pub use names::{fallback_name, phone};
pub use text::{hex, labelled, preview};
pub use types::{Chat, ChatInfo, Message, Receipt, STATUS_CHAT, Shown, status};

pub struct Store {
    db: Mutex<Connection>,
    /// Groups count as unread only when they name you (Telegram: big groups and channels
    /// are mostly read in passing). WhatsApp counts every unmuted one.
    quiet_groups: AtomicBool,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}
