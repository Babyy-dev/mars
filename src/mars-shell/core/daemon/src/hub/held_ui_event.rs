use std::time::{Duration, Instant};

use super::inner::Inner;
use super::line::Line;
use super::outbox::Outbox;

pub(super) const HOLD_UI: Duration = Duration::from_secs(5);

pub(super) struct HeldUiEvent {
    pub(super) at: Instant,
    pub(super) line: Line,
    pub(super) name: String,
}

pub(super) fn flush_held_ui(hub: &mut Inner, out: &Outbox) {
    while let Some(held) = hub.held_ui.pop_front() {
        if held.at.elapsed() < HOLD_UI {
            out.push(held.line);
        }
    }
}
