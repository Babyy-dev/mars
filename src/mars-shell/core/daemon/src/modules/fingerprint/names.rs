use std::mem;

use serde_json::json;
use tokio::task;

use super::choices;
use super::enrol::Enrol;
use super::heard::Heard;
use super::owner::Owner;
use super::prints::Slot;
use super::refusals;
use crate::mailbox::{CmdError, Reply};
use crate::module::Ctx;
use crate::modules::theme::trial::SettingsFiles;
use crate::util::send_if_listening;

pub(super) enum NamesTable {
    Shown(Vec<(String, String)>),
    StoredWithout(Vec<Slot>),
}

impl NamesTable {
    fn without(self, gone: &[Slot]) -> NamesTable {
        match self {
            NamesTable::Shown(names) => NamesTable::Shown(
                names
                    .into_iter()
                    .filter(|(slot, _)| !names_one_of(slot, gone))
                    .collect(),
            ),
            NamesTable::StoredWithout(mut dropped) => {
                dropped.extend_from_slice(gone);
                NamesTable::StoredWithout(dropped)
            }
        }
    }

    fn written(self, files: &SettingsFiles) -> Result<(), CmdError> {
        let names = match self {
            NamesTable::Shown(names) => names,
            NamesTable::StoredWithout(gone) => choices::read(files)
                .names
                .into_iter()
                .filter(|(slot, _)| !names_one_of(slot, &gone))
                .collect(),
        };
        choices::write_names(files, names)
    }
}

fn names_one_of(slot: &str, slots: &[Slot]) -> bool {
    slots.iter().any(|listed| listed.name() == slot)
}

pub(super) struct NamesAsked {
    pub(super) reply: Reply,
    pub(super) ends_naming: Option<Slot>,
}

#[derive(Default)]
pub(super) struct NamesWrites {
    wanted: Option<NamesTable>,
    waiting: Vec<NamesAsked>,
    writing: Option<Vec<NamesAsked>>,
    page_read_meanwhile: bool,
}

impl NamesWrites {
    fn want(&mut self, table: NamesTable, asked: Option<NamesAsked>) {
        self.wanted = Some(match (self.wanted.take(), table) {
            (Some(wanted), NamesTable::StoredWithout(gone)) => wanted.without(&gone),
            (_, table) => table,
        });
        self.waiting.extend(asked);
    }

    #[must_use]
    pub(super) fn settled(&self) -> bool {
        self.writing.is_none() && self.wanted.is_none()
    }

    fn next(&mut self) -> Option<NamesTable> {
        if self.writing.is_some() {
            return None;
        }
        let table = self.wanted.take()?;
        self.writing = Some(mem::take(&mut self.waiting));
        Some(table)
    }

    pub(super) fn page_read(&mut self) {
        if !self.settled() {
            self.page_read_meanwhile = true;
        }
    }
}

impl Owner {
    pub(super) fn write_names(&mut self, ctx: &Ctx, table: NamesTable, asked: NamesAsked) {
        self.names.want(table, Some(asked));
        self.start_names_write(ctx);
    }

    pub(super) fn forget_names_of_gone_prints(&mut self, ctx: &Ctx) {
        let Some(page) = self
            .page
            .as_mut()
            .filter(|page| page.prints_listed && page.prints.names_a_gone_print())
        else {
            return;
        };
        page.prints = page.prints.with_names_of_enrolled_only();
        let table = NamesTable::Shown(page.prints.stored_names());
        self.names.want(table, None);
        self.start_names_write(ctx);
    }

    fn start_names_write(&mut self, ctx: &Ctx) {
        let Some(table) = self.names.next() else {
            return;
        };
        let files = self.files.clone();
        let heard = self.heard.clone();
        ctx.spawn(async move {
            let outcome = task::spawn_blocking(move || table.written(&files))
                .await
                .unwrap_or_else(|error| Err(refusals::failed(&error)));
            send_if_listening(&heard, Heard::NamesWritten(outcome));
        });
    }

    pub(super) fn names_written(&mut self, ctx: &Ctx, outcome: &Result<(), CmdError>) {
        let asked = self.names.writing.take().unwrap_or_default();
        let anyone_asked = !asked.is_empty();
        for NamesAsked { reply, ends_naming } in asked {
            let naming = self.enrol.as_ref().and_then(Enrol::naming);
            if outcome.is_ok() && ends_naming.is_some() && naming == ends_naming {
                self.enrol = None;
            }
            reply.send(outcome.clone().map(|()| json!({})));
        }
        let page_stale = mem::take(&mut self.names.page_read_meanwhile);
        if ((outcome.is_err() && anyone_asked) || page_stale) && self.followed {
            self.read_page(ctx);
        }
        self.publish_page(ctx);
        self.start_names_write(ctx);
    }
}
