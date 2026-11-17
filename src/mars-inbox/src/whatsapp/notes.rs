//! WhatsApp's notifications: a chat's are crate::chat_notes'; a call's buttons are answered here.

use log::error;

use super::Wa;
use crate::chat_notes;
use crate::notify::Outcome;

pub async fn on_outcome(wa: &Wa, outcome: Outcome) {
    if let Outcome::Action(id, key) = &outcome
        && let Some(button) = wa.calls.button(*id, key)
    {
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
    chat_notes::on_outcome(wa, &wa.notes, wa.bus(), outcome).await;
}
