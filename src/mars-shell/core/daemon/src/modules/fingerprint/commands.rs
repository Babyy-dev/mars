use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::oneshot;
use tokio::task;

use super::admin_prompts;
use super::choices;
use super::enrol::Enrol;
use super::enrolment::{self, EnrolJob};
use super::heard::{Done, Heard};
use super::names::{NamesAsked, NamesTable};
use super::owner::Owner;
use super::page::{Changing, ReaderState};
use super::prints::{FULL, MOST, Slot};
use super::refusals::{
    self, ADDING, CHANGING, IN_USE, LOCKED, NO_DRIVER, NOT_CONNECTED, NOT_INSTALLED,
};
use super::removal::{self, Removal, RemovalJob, Removing};
use crate::args;
use crate::mailbox::{Cmd, CmdError, Reply};
use crate::module::Ctx;
use crate::util::send_if_listening;

pub(super) const ENROL: &str = "fingerprint.enrol";
pub(super) const ENROL_STOP: &str = "fingerprint.enrol_stop";
pub(super) const NAME: &str = "fingerprint.name";
pub(super) const REMOVE: &str = "fingerprint.remove";
pub(super) const REMOVE_ALL: &str = "fingerprint.remove_all";
pub(super) const SET: &str = "fingerprint.set";
const NOTHING_TO_SET: &str = "fingerprint.set needs unlock or admin_prompts";
const NOT_ADDING: &str = "No fingerprint is being added";
const NO_PRINTS: &str = "There are no fingerprints to remove";

#[derive(Clone, Copy)]
enum Asked {
    One,
    Every,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Switches {
    unlock: Option<bool>,
    admin_prompts: Option<bool>,
}

struct Renamed {
    slot: Slot,
    names: NamesTable,
}

struct RemovalPlan {
    removal: Removal,
    slots: Vec<Slot>,
}

struct Refused {
    reply: Reply,
    error: CmdError,
}

impl Refused {
    fn of(cmd: Cmd, error: CmdError) -> Refused {
        Refused {
            reply: cmd.reply,
            error,
        }
    }
}

fn slot_in(args: &Value) -> Result<Slot, CmdError> {
    let named = args::text(args, "slot")?;
    Slot::named(named).ok_or_else(|| CmdError::not_found(format!("no slot {named}")))
}

fn not_enrolled(slot: Slot) -> CmdError {
    CmdError::not_found(format!("no fingerprint in {}", slot.name()))
}

impl Owner {
    pub(super) fn answer(&mut self, ctx: &Ctx, cmd: Cmd) {
        if let Err(error) = ctx.acting() {
            return cmd.reply.err(error);
        }
        let answered = match cmd.verb.as_str() {
            ENROL => self.enrol(ctx, cmd),
            ENROL_STOP => self.enrol_stop(ctx, cmd),
            NAME => self.name(ctx, cmd),
            REMOVE => self.remove(ctx, cmd, Asked::One),
            REMOVE_ALL => self.remove(ctx, cmd, Asked::Every),
            SET => self.set(ctx, cmd),
            verb => {
                let error = CmdError::unknown(format!("no command {verb}"));
                return cmd.reply.err(error);
            }
        };
        if let Err(refused) = answered {
            refused.reply.err(refused.error);
        }
    }

    fn enrol(&mut self, ctx: &Ctx, cmd: Cmd) -> Result<(), Refused> {
        if let Err(error) = self.enrol_refusal() {
            if self.enrol.take_if(|enrol| enrol.shows_failure()).is_some() {
                self.publish_page(ctx);
            }
            return Err(Refused::of(cmd, error));
        }
        self.enrol_generation += 1;
        let (stop, stopped) = oneshot::channel();
        self.enrol = Some(Enrol::starting(self.enrol_generation, stop));
        ctx.spawn(enrolment::run(EnrolJob {
            generation: self.enrol_generation,
            root: self.root.clone(),
            reply: cmd.reply,
            stop: stopped,
            heard: self.heard.clone(),
        }));
        self.publish_page(ctx);
        Ok(())
    }

    fn enrol_refusal(&self) -> Result<(), CmdError> {
        self.reader_refusal()?;
        if !self.listing.listed() {
            return Err(refusals::unavailable(NOT_CONNECTED));
        }
        match self.page.as_ref().map(|page| page.reader) {
            Some(ReaderState::NoDriver) => return Err(refusals::unavailable(NO_DRIVER)),
            Some(ReaderState::NotInstalled) => return Err(refusals::unavailable(NOT_INSTALLED)),
            Some(ReaderState::Ready | ReaderState::None) | None => {}
        }
        if self
            .page
            .as_ref()
            .is_some_and(|page| page.prints.len() >= MOST)
        {
            return Err(CmdError::bad_request(FULL.into()));
        }
        Ok(())
    }

    fn reader_refusal(&self) -> Result<(), CmdError> {
        if self.enrol.as_ref().is_some_and(Enrol::holds_reader) {
            return Err(refusals::busy(ADDING));
        }
        if self.screen.locked {
            return Err(refusals::busy(LOCKED));
        }
        if self.removing.is_some() {
            return Err(refusals::busy(IN_USE));
        }
        Ok(())
    }

    fn enrol_stop(&mut self, ctx: &Ctx, cmd: Cmd) -> Result<(), Refused> {
        if self.enrol.take().is_none() {
            return Err(Refused::of(cmd, CmdError::not_found(NOT_ADDING.into())));
        }
        self.publish_page(ctx);
        cmd.reply.ok(json!({}));
        Ok(())
    }

    fn name(&mut self, ctx: &Ctx, cmd: Cmd) -> Result<(), Refused> {
        let Renamed { slot, names } = match self.renamed(&cmd.args) {
            Ok(renamed) => renamed,
            Err(error) => return Err(Refused::of(cmd, error)),
        };
        let asked = NamesAsked {
            reply: cmd.reply,
            ends_naming: Some(slot),
        };
        self.write_names(ctx, names, asked);
        self.publish_page(ctx);
        Ok(())
    }

    fn renamed(&mut self, args: &Value) -> Result<Renamed, CmdError> {
        let slot = slot_in(args)?;
        let typed = args::text(args, "name")?;
        let Some(page) = self.page.as_mut() else {
            return Err(not_enrolled(slot));
        };
        let name = page.prints.checked_name(slot, typed)?;
        page.prints = page.prints.with_name(slot, name);
        Ok(Renamed {
            slot,
            names: NamesTable::Shown(page.prints.stored_names()),
        })
    }

    fn remove(&mut self, ctx: &Ctx, cmd: Cmd, asked: Asked) -> Result<(), Refused> {
        let RemovalPlan { removal, slots } = match self.removal_plan(&cmd.args, asked) {
            Ok(plan) => plan,
            Err(error) => return Err(Refused::of(cmd, error)),
        };
        let (stop, stopped) = oneshot::channel();
        self.removing = Some(Removing::new(slots.clone(), stop));
        ctx.spawn(removal::run(RemovalJob {
            removal,
            slots,
            reply: cmd.reply,
            stop: stopped,
            heard: self.heard.clone(),
        }));
        self.publish_page(ctx);
        Ok(())
    }

    fn removal_plan(&self, args: &Value, asked: Asked) -> Result<RemovalPlan, CmdError> {
        self.reader_refusal()?;
        let prints = self.page.as_ref().map(|page| &page.prints);
        let (removal, slots) = match asked {
            Asked::One => {
                let slot = slot_in(args)?;
                if !prints.is_some_and(|prints| prints.holds(slot)) {
                    return Err(not_enrolled(slot));
                }
                (Removal::One(slot), vec![slot])
            }
            Asked::Every => {
                let slots = prints
                    .map(|prints| prints.slots().to_vec())
                    .unwrap_or_default();
                if slots.is_empty() {
                    return Err(CmdError::not_found(NO_PRINTS.into()));
                }
                (Removal::Every, slots)
            }
        };
        Ok(RemovalPlan { removal, slots })
    }

    fn set(&mut self, ctx: &Ctx, cmd: Cmd) -> Result<(), Refused> {
        let Switches {
            unlock,
            admin_prompts: admin,
        } = match self.switches_wanted(&cmd.args) {
            Ok(wanted) => wanted,
            Err(error) => return Err(Refused::of(cmd, error)),
        };
        self.changing = Changing {
            unlock: unlock.is_some(),
            admin_prompts: admin.is_some(),
        };
        let root = self.root.clone();
        let files = self.files.clone();
        let heard = self.heard.clone();
        ctx.spawn(async move {
            let changed = task::spawn_blocking(move || {
                let outcome = unlock
                    .map_or(Ok(()), |on| choices::write_unlock(&files, on))
                    .and_then(|()| admin.map_or(Ok(()), |on| admin_prompts::change(&root, on)));
                let admin_after = admin.map(|_| admin_prompts::read(&root));
                (outcome, admin_after)
            })
            .await;
            let (outcome, admin_after) =
                changed.unwrap_or_else(|error| (Err(refusals::failed(&error)), None));
            let done = Done {
                outcome,
                reply: cmd.reply,
            };
            send_if_listening(
                &heard,
                Heard::Set {
                    unlock,
                    admin: admin_after,
                    done,
                },
            );
        });
        self.publish_page(ctx);
        Ok(())
    }

    fn switches_wanted(&self, args: &Value) -> Result<Switches, CmdError> {
        let wanted: Switches = serde_json::from_value(args.clone())
            .map_err(|error| CmdError::bad_request(error.to_string()))?;
        if wanted.unlock.is_none() && wanted.admin_prompts.is_none() {
            return Err(CmdError::bad_request(NOTHING_TO_SET.into()));
        }
        if self.changing.any() {
            return Err(refusals::busy(CHANGING));
        }
        Ok(wanted)
    }
}
