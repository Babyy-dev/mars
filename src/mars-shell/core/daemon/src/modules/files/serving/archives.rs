use std::path::{Path, PathBuf};

use serde_json::json;

use super::Serving;
use crate::mailbox::{Cmd, CmdError, Reply};
use crate::modules::files::{Done, archive, commands, listing};
use crate::util::wire_path::wire_path;

impl Serving {
    pub(super) async fn follow_into_archive(
        &mut self,
        path: PathBuf,
        generation: u64,
        inside: archive::Inside,
    ) {
        let archive = inside.archive.clone();
        self.archives
            .follow(path, generation, inside, &mut self.jobs);
        self.show_archive(&archive).await;
    }

    pub(super) async fn archive_stepped(
        &mut self,
        archive: PathBuf,
        generation: u64,
        step: archive::Step,
    ) {
        if !self
            .archives
            .stepped(archive.clone(), generation, step, &mut self.jobs)
        {
            return;
        }
        self.forget_stale_copies();
        self.show_archive(&archive).await;
    }

    async fn show_archive(&mut self, archive: &Path) {
        let mime = self.mime().await;
        for (folder, generation, shown) in self.archives.shown(archive, &mime) {
            if self.folders.show_archive_folder(&folder, generation, shown) {
                self.publish_folder(&folder);
            }
        }
        self.folders.watch_archives(&self.archives.archives());
    }

    pub(super) fn drop_closed_archives(&mut self) {
        let dropped = self
            .archives
            .keep_only(|folder| self.folders.is_open(folder));
        if !dropped.is_empty() {
            self.folders.watch_archives(&self.archives.archives());
        }
        self.forget_stale_copies();
    }

    pub(super) fn forget_stale_copies(&mut self) {
        let stale = self.archives.take_stale_copies();
        if stale.is_empty() {
            return;
        }
        self.jobs.spawn_blocking(move || {
            for folder in &stale {
                archive::unpack::remove_folder(folder);
            }
            Done::Finished
        });
    }

    pub(super) async fn answer_unpack(&mut self, cmd: Cmd) {
        let path = match commands::absolute(&cmd.args, "path") {
            Ok(path) => path,
            Err(error) => return cmd.reply.err(error),
        };
        let most = cmd.args["preview"]
            .as_bool()
            .unwrap_or(false)
            .then_some(listing::LARGEST_PREVIEWED_BYTES);
        self.unpack(path, most, cmd.reply).await;
    }

    async fn unpack(&mut self, path: PathBuf, most: Option<u64>, reply: Reply) {
        let mime = self.mime().await;
        let asked = archive::unpack::Unpacking {
            password: self.archives.password_for(&path),
            copies: self.archives.copies(),
            declared_size: self.archives.declared_size(&path),
            path: path.clone(),
            most,
        };
        self.jobs.spawn(async move {
            Done::Unpacked {
                result: archive::unpack::unpacked(asked, mime).await,
                path,
                reply,
            }
        });
    }

    pub(super) fn unpack_finished(
        &mut self,
        path: PathBuf,
        reply: Reply,
        result: Result<archive::unpack::Copied, CmdError>,
    ) {
        match result {
            Err(error) if error.code == "encrypted" => {
                self.archives.wait_for_password(path, reply);
            }
            Err(error) => reply.err(error),
            Ok(copied) => {
                reply.ok(json!({"path": wire_path(&copied.path)}));
                self.archives.unpacked(&path, copied);
            }
        }
    }

    pub(super) async fn answer_password(&mut self, cmd: Cmd) {
        let Cmd { args, reply, .. } = cmd;
        let prompt = args["id"].as_str().unwrap_or_default().to_string();
        let Some(text) = args["text"].as_str().map(str::to_string) else {
            return reply.err(CmdError::bad_request("text: the password".into()));
        };
        let waiting = self.archives.answered(&prompt, text, &mut self.jobs);
        reply.ok(json!({}));
        for archive::password::Waiting { path, reply } in waiting {
            self.unpack(path, None, reply).await;
        }
    }

    pub(super) fn cancel_password(&mut self, cmd: Cmd) {
        let prompt = cmd.args["id"].as_str().unwrap_or_default();
        self.archives.canceled(prompt);
        cmd.reply.ok(json!({}));
    }

    pub(super) fn asks_for_password(&self, cmd: &Cmd) -> bool {
        cmd.args["id"]
            .as_str()
            .is_some_and(|prompt| self.archives.asks_in(prompt))
    }
}
