use std::time::{Duration, Instant};

use serde_json::json;

use super::chats::ChatKey;
use super::commands::{arg, arg_key};
use super::{Reader, Tag};
use crate::mailbox::Cmd;

const TOLD_AGAIN_AFTER: Duration = Duration::from_secs(8);
const TAKEN_BACK_AFTER: Duration = Duration::from_secs(5);
const STOPPED: &str = "";

pub(super) struct Typing {
    told_at: Instant,
    until: Instant,
}

impl Reader {
    pub(super) fn typing(&mut self, cmd: Cmd) {
        let key = arg_key(&cmd);
        let what = arg(&cmd, "what");
        let now = Instant::now();
        if what == STOPPED {
            if self.typing.remove(&key).is_some() {
                self.tell_typing(&key, STOPPED);
            }
            return cmd.reply.ok(json!({}));
        }
        let told_at = match self.typing.get(&key) {
            Some(told) if now.duration_since(told.told_at) < TOLD_AGAIN_AFTER => told.told_at,
            _ => {
                self.tell_typing(&key, &what);
                now
            }
        };
        let until = now + TAKEN_BACK_AFTER;
        self.typing.insert(key, Typing { told_at, until });
        cmd.reply.ok(json!({}));
    }

    pub(super) fn typing_ended(&mut self, key: &ChatKey) {
        self.typing.remove(key);
    }

    pub(super) fn typing_due(&self) -> Option<Instant> {
        self.typing.values().map(|told| told.until).min()
    }

    pub(super) fn take_typing_back(&mut self, now: Instant) {
        let idle: Vec<ChatKey> = self
            .typing
            .iter()
            .filter(|(_, told)| told.until <= now)
            .map(|(key, _)| key.clone())
            .collect();
        for key in idle {
            self.typing.remove(&key);
            self.tell_typing(&key, STOPPED);
        }
    }

    fn tell_typing(&self, key: &ChatKey, what: &str) {
        let args = vec![key.chat.clone().into(), what.into()];
        self.ask(&key.service, "Typing", args, Tag::Told);
    }
}
