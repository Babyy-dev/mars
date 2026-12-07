use serde_json::json;

use super::admin_prompts::AdminPrompts;
use super::enrol::{EnrolNews, Outcome};
use super::heard::{Done, Heard};
use super::names::{NamesAsked, NamesTable};
use super::owner::{EVENTS, Owner};
use super::page::{Changing, PageFacts};
use super::prints::Slot;
use super::reader::{Confirming, Scan, UsbId};
use super::refusals;
use super::unlock::{Reading, UnlockState};
use super::unlocking::Said;
use crate::module::Ctx;

impl Owner {
    pub(super) fn heard(&mut self, ctx: &Ctx, news: Heard) {
        match news {
            Heard::Scanned(scan) => self.scanned(ctx, scan),
            Heard::FprintdAnswered { usb, serves } => self.fprintd_answered(ctx, usb, serves),
            Heard::PageRead { generation, facts } => self.page_read(ctx, generation, facts),
            Heard::AdminRead(admin) => {
                if let Some(page) = self.page.as_mut() {
                    page.admin = admin;
                    self.publish_page(ctx);
                }
            }
            Heard::UnlockReady { run, facts } => {
                if self.unlocking.is_current(run) && self.unlock_unwanted(ctx).is_none() {
                    self.unlocking.ready(ctx, &self.heard, facts);
                    self.publish_unlock(ctx);
                }
            }
            Heard::Unlock { run, reading } => {
                if self.unlocking.is_current(run) {
                    let said = self.unlocking.heard(reading);
                    say(ctx, said.as_ref());
                    self.publish_unlock(ctx);
                } else if reading == Reading::Missed
                    && let Some(said) = self.unlocking.missed_after_its_run(run)
                {
                    say(ctx, Some(&said));
                    self.publish_unlock(ctx);
                }
            }
            Heard::FprintdCame { run } => {
                if self.unlocking.is_current(run) {
                    self.rethink_unlock(ctx);
                }
            }
            Heard::Enrol { generation, news } => self.enrol_heard(ctx, generation, news),
            Heard::NamesWritten(outcome) => self.names_written(ctx, &outcome),
            Heard::Removed { slots, done } => self.removed(ctx, slots, done),
            Heard::Set {
                unlock,
                admin,
                done,
            } => self.set_done(ctx, unlock, admin, done),
        }
    }

    fn page_read(&mut self, ctx: &Ctx, generation: u64, facts: PageFacts) {
        if generation != self.page_generation || !self.followed {
            return;
        }
        let names_settled = self.names.settled();
        self.names.page_read();
        if !names_settled && self.page.is_some() {
            return;
        }
        self.page = Some(facts);
        if names_settled {
            self.forget_names_of_gone_prints(ctx);
        }
        self.publish_page(ctx);
    }

    fn scanned(&mut self, ctx: &Ctx, scan: Scan) {
        self.known_readers = Some(scan.known);
        self.sysfs_listing = scan.listing;
        if self.confirming.map(|confirming| confirming.usb) != scan.unconfirmed {
            self.confirming = scan.unconfirmed.map(Confirming::asked);
            if let Some(usb) = scan.unconfirmed {
                self.ask_fprintd_about(ctx, usb);
            }
        }
        self.relist(ctx);
    }

    fn fprintd_answered(&mut self, ctx: &Ctx, usb: UsbId, serves: bool) {
        let Some(confirming) = self
            .confirming
            .as_mut()
            .filter(|confirming| confirming.usb == usb)
        else {
            return;
        };
        confirming.serves = serves;
        self.relist(ctx);
    }

    fn relist(&mut self, ctx: &Ctx) {
        let listing = self.sysfs_listing.confirmed(self.confirming);
        if listing != self.listing {
            self.listing = listing;
            self.publish_reader(ctx);
            if self.followed {
                self.read_page(ctx);
                self.publish_page(ctx);
            }
        }
        self.rethink_unlock(ctx);
    }

    fn enrol_heard(&mut self, ctx: &Ctx, generation: u64, news: EnrolNews) {
        let Some(enrol) = self
            .enrol
            .as_mut()
            .filter(|enrol| enrol.generation == generation)
        else {
            return answer_stale(news);
        };
        match enrol.heard(news) {
            Outcome::Nothing => {}
            Outcome::Touched { good, hint } => {
                ctx.event(
                    EVENTS,
                    "fingerprint.touched",
                    json!({ "good": good, "hint": hint }),
                );
            }
            Outcome::Completed(slot) => {
                if let Some(page) = self.page.as_mut() {
                    page.prints = page.prints.with_enrolled(slot);
                }
                if self.followed {
                    self.read_page(ctx);
                }
            }
            Outcome::Ended => self.enrol = None,
            Outcome::Answer { reply, answer } => {
                if answer.is_err() && !enrol.shows_failure() {
                    self.enrol = None;
                }
                self.publish_page(ctx);
                return reply.send(answer);
            }
        }
        self.publish_page(ctx);
    }

    fn removed(&mut self, ctx: &Ctx, slots: Vec<Slot>, done: Done) {
        self.removing = None;
        let Done { outcome, reply } = done;
        if let Err(error) = outcome {
            if self.followed {
                self.read_page(ctx);
            }
            self.publish_page(ctx);
            return reply.err(error);
        }
        let names = match self.page.as_mut() {
            Some(page) => {
                page.prints = page.prints.without(&slots);
                NamesTable::Shown(page.prints.stored_names())
            }
            None => NamesTable::StoredWithout(slots),
        };
        let asked = NamesAsked {
            reply,
            ends_naming: None,
        };
        self.write_names(ctx, names, asked);
        self.publish_page(ctx);
    }

    fn set_done(
        &mut self,
        ctx: &Ctx,
        unlock: Option<bool>,
        admin: Option<AdminPrompts>,
        done: Done,
    ) {
        self.changing = Changing::default();
        if let Some(page) = self.page.as_mut() {
            if let (Some(unlock), Ok(())) = (unlock, &done.outcome) {
                page.unlock = unlock;
            }
            if let Some(admin) = admin {
                page.admin = admin;
            }
        }
        if done.outcome.is_err() && self.followed {
            self.read_page(ctx);
        }
        self.publish_page(ctx);
        if unlock.is_some() && done.outcome.is_ok() {
            self.unlocking.rest(UnlockState::Off);
            self.rethink_unlock(ctx);
        }
        done.reply.send(done.outcome.map(|()| json!({})));
    }
}

fn say(ctx: &Ctx, said: Option<&Said>) {
    match said {
        Some(Said::Matched) => ctx.event(EVENTS, "fingerprint.matched", json!({})),
        Some(Said::Missed(message)) => {
            ctx.event(EVENTS, "fingerprint.missed", json!({ "message": message }));
        }
        None => {}
    }
}

fn answer_stale(news: EnrolNews) {
    match news {
        EnrolNews::Claimed { reply, .. } => reply.err(refusals::stopped()),
        EnrolNews::Refused { error, reply } | EnrolNews::StartFailed { error, reply } => {
            reply.err(error);
        }
        EnrolNews::Scanning
        | EnrolNews::Dismissed
        | EnrolNews::Status(_)
        | EnrolNews::Present(_)
        | EnrolNews::Failed(_) => {}
    }
}
