use std::time::{Duration, Instant};

use jiff::tz::TimeZone;

use super::super::look;

const ACTIVITY_LASTS: Duration = Duration::from_secs(25);

#[derive(Clone, Debug)]
struct Doing {
    who: String,
    what: String,
    until: Instant,
}

#[derive(Clone, Debug, Default)]
pub(in super::super) struct About {
    doing: Vec<Doing>,
    presence: String,
    group: bool,
}

impl About {
    pub(super) fn reset(&mut self, group: bool) {
        self.doing.clear();
        self.presence.clear();
        self.group = group;
    }

    pub(in super::super) fn activity(&mut self, who: &str, what: &str, now: Instant) {
        self.doing.retain(|d| d.who != who);
        if !what.is_empty() {
            self.doing.push(Doing {
                who: who.to_string(),
                what: what.to_string(),
                until: now + ACTIVITY_LASTS,
            });
        }
    }

    pub(super) fn said(&mut self, who: &str, now: Instant) {
        if self.doing.iter().any(|d| d.who == who) {
            self.activity(who, "", now);
        } else if self.doing.len() == 1 {
            self.doing.clear();
        }
    }

    pub(in super::super) fn seen(&mut self, online: bool, at: i64, now: i64, tz: &TimeZone) {
        self.presence = if online {
            "online".into()
        } else if at != 0 {
            look::last_seen(at, now, tz)
        } else {
            String::new()
        };
    }

    pub(in super::super) fn lapse(&mut self, now: Instant) -> bool {
        let n = self.doing.len();
        self.doing.retain(|d| d.until > now);
        n != self.doing.len()
    }

    pub(in super::super) fn next_lapse(&self) -> Option<Instant> {
        self.doing.iter().map(|d| d.until).min()
    }

    pub(super) fn text(&self) -> String {
        let Some(Doing { who, what, .. }) = self.doing.first() else {
            return self.presence.clone();
        };
        let doing = if what == "recording" {
            "recording a voice message…"
        } else {
            "typing…"
        };
        if self.group && !who.is_empty() {
            format!("{who} is {doing}")
        } else {
            doing.into()
        }
    }

    pub(super) fn typing(&self) -> bool {
        self.doing.iter().any(|d| d.what == "typing")
    }
}
