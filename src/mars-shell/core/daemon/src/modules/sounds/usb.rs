use std::io;
use std::time::Duration;

use tokio::time::Instant;

use super::events::{DEVICE_ADDED, DEVICE_REMOVED, EventId};
use crate::util::uevent::{Uevent, Uevents};

const QUIET_AFTER_WAKING: Duration = Duration::from_secs(10);
const ONE_SOUND_PER: Duration = Duration::from_secs(1);
const SLEEP_NOTICED_OVER: Duration = Duration::from_secs(1);
const USB_DEVICE: &str = "usb_device";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Plugged {
    In,
    Out,
}

impl Plugged {
    #[must_use]
    pub(super) fn event(self) -> EventId {
        EventId::named(match self {
            Plugged::In => DEVICE_ADDED,
            Plugged::Out => DEVICE_REMOVED,
        })
    }
}

#[must_use]
pub(super) fn plugged(uevents: &[Uevent]) -> Option<Plugged> {
    let mut seen = None;
    for uevent in uevents {
        if uevent.field("SUBSYSTEM") != Some("usb") || uevent.field("DEVTYPE") != Some(USB_DEVICE) {
            continue;
        }
        match uevent.field("ACTION") {
            Some("add") => return Some(Plugged::In),
            Some("remove") => seen = Some(Plugged::Out),
            _ => {}
        }
    }
    seen
}

pub(super) struct UsbSounds {
    quiet_until: Instant,
    asleep_seen: Duration,
    last_sound: Option<Instant>,
}

impl UsbSounds {
    #[must_use]
    pub(super) fn started(now: Instant, asleep: Duration) -> UsbSounds {
        UsbSounds {
            quiet_until: now + QUIET_AFTER_WAKING,
            asleep_seen: asleep,
            last_sound: None,
        }
    }

    pub(super) fn notice_sleep(&mut self, now: Instant, asleep: Duration) {
        if asleep > self.asleep_seen + SLEEP_NOTICED_OVER {
            self.quiet_until = now + QUIET_AFTER_WAKING;
        }
        self.asleep_seen = self.asleep_seen.max(asleep);
    }

    #[must_use]
    pub(super) fn heard(
        &mut self,
        plugged: Plugged,
        now: Instant,
        asleep: Duration,
    ) -> Option<EventId> {
        self.notice_sleep(now, asleep);
        if now < self.quiet_until {
            return None;
        }
        if self
            .last_sound
            .is_some_and(|last| now.duration_since(last) < ONE_SOUND_PER)
        {
            return None;
        }
        self.last_sound = Some(now);
        Some(plugged.event())
    }
}

pub(super) fn opened() -> Option<Uevents> {
    Uevents::open()
        .inspect_err(|error: &io::Error| {
            log::warn!("sounds: no uevents ({error}), so no USB sounds");
        })
        .ok()
}
