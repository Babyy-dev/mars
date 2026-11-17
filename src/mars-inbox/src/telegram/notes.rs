//! Telegram's notifications: a chat's, as crate::chat_notes has them.

use super::Tg;
use crate::chat_notes;
use crate::notify::Outcome;

pub async fn on_outcome(tg: &Tg, outcome: Outcome) {
    chat_notes::on_outcome(tg, &tg.notes, tg.bus.get(), outcome).await;
}
