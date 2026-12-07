use tokio::sync::mpsc::UnboundedSender;

use super::admin_prompts::AdminPrompts;
use super::enrol::EnrolNews;
use super::lid::LidSwitch;
use super::page::PageFacts;
use super::prints::Slot;
use super::reader::{Scan, UsbId};
use super::unlock::Reading;
use crate::mailbox::{CmdError, Reply};
use crate::util::send_if_listening;

pub(super) struct Done {
    pub(super) outcome: Result<(), CmdError>,
    pub(super) reply: Reply,
}

pub(super) struct UnlockFacts {
    pub(super) switched_on: bool,
    pub(super) lid_shut: bool,
    pub(super) lid: Option<LidSwitch>,
}

impl UnlockFacts {
    #[must_use]
    pub(super) fn unread() -> UnlockFacts {
        UnlockFacts {
            switched_on: true,
            lid_shut: false,
            lid: None,
        }
    }
}

pub(super) enum Heard {
    Scanned(Scan),
    FprintdAnswered {
        usb: UsbId,
        serves: bool,
    },
    PageRead {
        generation: u64,
        facts: PageFacts,
    },
    AdminRead(AdminPrompts),
    UnlockReady {
        run: u64,
        facts: UnlockFacts,
    },
    Unlock {
        run: u64,
        reading: Reading,
    },
    FprintdCame {
        run: u64,
    },
    Enrol {
        generation: u64,
        news: EnrolNews,
    },
    NamesWritten(Result<(), CmdError>),
    Removed {
        slots: Vec<Slot>,
        done: Done,
    },
    Set {
        unlock: Option<bool>,
        admin: Option<AdminPrompts>,
        done: Done,
    },
}

pub(super) struct Told {
    pub(super) generation: u64,
    pub(super) heard: UnboundedSender<Heard>,
}

impl Told {
    pub(super) fn enrol(&self, news: EnrolNews) {
        send_if_listening(
            &self.heard,
            Heard::Enrol {
                generation: self.generation,
                news,
            },
        );
    }

    pub(super) fn reading(&self, reading: Reading) {
        send_if_listening(
            &self.heard,
            Heard::Unlock {
                run: self.generation,
                reading,
            },
        );
    }

    pub(super) fn fprintd_came(&self) {
        send_if_listening(
            &self.heard,
            Heard::FprintdCame {
                run: self.generation,
            },
        );
    }
}
