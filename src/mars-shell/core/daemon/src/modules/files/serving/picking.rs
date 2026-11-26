use std::path::PathBuf;

use serde_json::{Value, json};

use super::{Serving, within_limit};
use crate::hub::Hub;
use crate::mailbox::{Cmd, CmdError, Reply};
use crate::modules::files::memory::Memory;
use crate::modules::files::picks::{self, PickEnd, Request};
use crate::modules::files::{Done, PickDone};
use crate::util::file_chooser::PickArgs;
use crate::util::xdg;

impl Serving {
    pub(super) async fn start_pick(&mut self, cmd: Cmd) {
        let Cmd { args, reply, .. } = cmd;
        let args: PickArgs = match serde_json::from_value(args) {
            Ok(args) => args,
            Err(error) => return reply.err(CmdError::bad_request(format!("files.pick: {error}"))),
        };
        self.mime().await;
        let memory = self.memory().await.clone();
        let ticket = self.picks.starting(args.pick.clone());
        let hub = self.ctx.hub.clone();
        self.jobs.spawn(async move {
            Done::Pick(Box::new(PickDone::Started {
                ticket,
                started: prepared_pick(args, &memory, &hub).await,
                reply,
            }))
        });
    }

    pub(super) async fn pick_finished(&mut self, done: PickDone) {
        match done {
            PickDone::Started {
                ticket,
                reply,
                started,
            } => self.pick_started(ticket, reply, started).await,
            PickDone::Checked {
                end,
                filter,
                paths,
                reply,
            } => self.pick_checked(&end, filter, paths, reply).await,
        }
    }

    async fn pick_started(
        &mut self,
        ticket: u64,
        reply: Reply,
        started: Result<(Request, PathBuf), CmdError>,
    ) {
        if !self.picks.started(ticket) {
            return reply.err(CmdError::canceled("the app closed its request".into()));
        }
        let (request, folder) = match started {
            Ok(started) => started,
            Err(error) => return reply.err(error),
        };
        self.mime().await;
        self.memory().await;
        let memory = self.memory.get_or_insert_with(Memory::default);
        self.picks.add(request, memory, &folder, reply);
    }

    pub(super) fn cancel_pick(&mut self, cmd: Cmd) {
        let token = cmd
            .args
            .get("pick")
            .and_then(Value::as_str)
            .unwrap_or_default();
        self.picks.cancel_by_token(token);
        cmd.reply.ok(json!({}));
    }

    pub(super) async fn answer_pick(&mut self, cmd: Cmd) {
        let Cmd { args, reply, .. } = cmd;
        let end = match pick_end(args) {
            Ok(end) => end,
            Err(error) => return reply.err(error),
        };
        let mime = self.mime().await;
        let asked = match self.picks.asked(&end) {
            Ok(asked) => asked,
            Err(error) => return reply.err(error),
        };
        let filter = asked.filter;
        self.jobs.spawn(async move {
            let paths = within_limit(move || asked.paths(&mime))
                .await
                .unwrap_or_else(|| {
                    Err(CmdError::new(
                        "timeout",
                        "the chosen place didn't answer in time".into(),
                    ))
                });
            Done::Pick(Box::new(PickDone::Checked {
                end,
                filter,
                paths,
                reply,
            }))
        });
    }

    async fn pick_checked(
        &mut self,
        end: &PickEnd,
        filter: Option<usize>,
        paths: Result<Vec<PathBuf>, CmdError>,
        reply: Reply,
    ) {
        let ending = match paths.and_then(|paths| self.picks.answer(end, filter, paths)) {
            Ok(ending) => ending,
            Err(error) => return reply.err(error),
        };
        let memory = self.memory().await;
        memory.remember_app(&ending.memory_key, ending.remembered);
        if let Some(folder) = &ending.answered_in {
            memory.remember_folder(folder, crate::util::now_ms());
        }
        let recent = memory.recent_folders();
        self.folders.set_recent_folders(recent, &mut self.jobs);
        self.save_memory();
        reply.ok(json!({}));
    }

    pub(super) async fn end_pick_unanswered(&mut self, cmd: Cmd) {
        let Cmd { args, reply, .. } = cmd;
        let ending = match pick_end(args).and_then(|end| self.picks.cancel(&end)) {
            Ok(ending) => ending,
            Err(error) => return reply.err(error),
        };
        let memory = self.memory().await;
        let mut remembered = ending.remembered;
        if remembered.folder.is_none() {
            remembered.folder = memory
                .app(&ending.memory_key)
                .and_then(|app| app.folder.clone());
        }
        memory.remember_app(&ending.memory_key, remembered);
        self.save_memory();
        reply.ok(json!({}));
    }
}

fn pick_end(args: Value) -> Result<PickEnd, CmdError> {
    serde_json::from_value(args)
        .map_err(|error| CmdError::bad_request(format!("the pick's answer: {error}")))
}

async fn prepared_pick(
    mut args: PickArgs,
    memory: &Memory,
    hub: &Hub,
) -> Result<(Request, PathBuf), CmdError> {
    args.app = picks::named(args.app, hub).await;
    let request = picks::request(args)?;
    let candidates = request.start_folders(memory);
    let folder = within_limit(move || candidates.into_iter().find(|folder| folder.is_dir()))
        .await
        .flatten()
        .unwrap_or_else(xdg::home);
    Ok((request, folder))
}
