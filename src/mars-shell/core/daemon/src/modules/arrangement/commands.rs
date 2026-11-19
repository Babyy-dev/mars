use std::path::PathBuf;

use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;

use super::arranging::{Arranging, MIRROR_ANSWER, NotApplied, failed};
use super::change::{Change, ChangeError, What};
use super::identity::ScreenId;
use super::layout::LayoutError;
use super::screen::Use;
use super::trial::Tick;
use crate::mailbox::{Cmd, CmdError};
use crate::util::file_chooser::{self, Ask};
use crate::util::send_if_listening;

const PROFILE_TITLE: &str = "Colour profile";
const PROFILE_FILTER: &str = "ICC profiles";
const PROFILE_GLOBS: [&str; 4] = ["*.icc", "*.icm", "*.ICC", "*.ICM"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    OnThePage,
    InANote,
}

pub(super) struct Chosen {
    cmd: Cmd,
    id: ScreenId,
    path: Result<Option<PathBuf>, CmdError>,
}

fn layout_error(error: LayoutError) -> CmdError {
    match error {
        LayoutError::UnknownThing => {
            CmdError::new("unknown_thing", "That screen isn't connected".into())
        }
        LayoutError::LastScreen => {
            CmdError::new("last_screen", "Another screen has to stay on".into())
        }
        LayoutError::NotInThePicture => {
            CmdError::bad_request("only a main or extended screen has a place".into())
        }
    }
}

fn change_error(error: ChangeError) -> CmdError {
    match error {
        ChangeError::BadRequest(text) => CmdError::bad_request(text),
        ChangeError::Layout(error) => layout_error(error),
    }
}

impl Arranging {
    pub(super) async fn command(&mut self, cmd: Cmd, chooser: &UnboundedSender<Chosen>) {
        if let Err(denied) = self.ctx.acting() {
            return cmd.reply.err(denied);
        }
        let answer = match cmd.verb.as_str() {
            "arrangement.place"
            | "arrangement.main"
            | "arrangement.use"
            | "arrangement.set"
            | "arrangement.profile" => match Change::asked(&cmd.verb, &cmd.args) {
                Ok(change) => self.changed(&change, Asked::OnThePage).await,
                Err(error) => Err(change_error(error)),
            },
            "arrangement.keep" => self.kept().await,
            "arrangement.revert" => self.reverted().await,
            "arrangement.choose" => self.choices_changed(&cmd.args).await,
            "arrangement.answered" => self.answered(&cmd.args).await,
            "arrangement.profile.choose" => return self.choose_profile(cmd, chooser),
            verb => Err(CmdError::unknown(format!("no command {verb}"))),
        };
        cmd.reply.send(answer.map(|()| json!({})));
    }

    async fn changed(&mut self, change: &Change, asked: Asked) -> Result<(), CmdError> {
        let tried = change.risky() && asked == Asked::OnThePage;
        if tried && self.trial.is_some() {
            return Err(CmdError::new(
                "trying",
                "Keep or undo the last change first".into(),
            ));
        }
        let before = self.in_effect().clone();
        let after = change
            .applied(&before, &self.connected)
            .map_err(change_error)?;
        if let Err(not_applied) = self.applied(&before, &after).await {
            if matches!(not_applied, NotApplied::Failed(_)) {
                let wanted = if tried { &after } else { &before };
                self.shown_after_a_failure(wanted, tried).await;
                self.publish();
            }
            return Err(not_applied.into());
        }
        if tried {
            self.trial_began(after);
        } else if let Some(trial) = self.trial.as_mut() {
            trial.tried = after;
        } else {
            self.saved = after;
            let written = self.written().await;
            self.publish();
            return written;
        }
        self.publish();
        Ok(())
    }

    async fn kept(&mut self) -> Result<(), CmdError> {
        let Some(trial) = &self.trial else {
            return Ok(());
        };
        self.saved = trial.tried.clone();
        self.trial_ended();
        let written = self.written().await;
        self.publish();
        written
    }

    pub(super) async fn reverted(&mut self) -> Result<(), CmdError> {
        let Some(trial) = &self.trial else {
            return Ok(());
        };
        let tried = trial.tried.clone();
        let saved = self.saved.clone();
        let applied = self.applied(&tried, &saved).await;
        match &applied {
            Ok(()) => self.trial_ended(),
            Err(NotApplied::WouldGoDark) => self.going_back_waits(),
            Err(NotApplied::Failed(_)) => {
                self.shown_after_a_failure(&saved, true).await;
                self.going_back_waits();
            }
        }
        self.publish();
        applied.map_err(CmdError::from)
    }

    fn going_back_waits(&mut self) {
        if let Some(trial) = self.trial.as_mut() {
            trial.seconds_left = 0;
        }
    }

    pub(super) async fn tick(&mut self) {
        let Some(trial) = self.trial.as_mut() else {
            return;
        };
        match trial.ticked() {
            Tick::StillWaiting => self.publish(),
            Tick::TimeIsUp => {
                if let Err(error) = self.reverted().await {
                    log::warn!("arrangement: going back after the trial: {}", error.msg);
                }
            }
            Tick::StillGoingBack => {
                if let Err(error) = self.reverted().await {
                    log::debug!("arrangement: still going back: {}", error.msg);
                }
            }
        }
    }

    async fn choices_changed(&mut self, args: &Value) -> Result<(), CmdError> {
        let Some(remembered) = self.remembered.as_mut() else {
            return Err(CmdError::unavailable("no screens read yet".into()));
        };
        remembered.choices = remembered
            .choices
            .chosen(args)
            .map_err(CmdError::bad_request)?;
        let written = self.written().await;
        self.publish();
        written
    }

    async fn answered(&mut self, args: &Value) -> Result<(), CmdError> {
        let Some(id) = args
            .get("key")
            .and_then(Value::as_str)
            .and_then(|key| key.strip_prefix(MIRROR_ANSWER))
            .map(|id| ScreenId(id.into()))
        else {
            return Ok(());
        };
        if self.connected.output(&id).is_none() {
            return Ok(());
        }
        let change = Change {
            id,
            what: What::Use(Use::Mirror),
        };
        self.changed(&change, Asked::InANote).await
    }

    fn choose_profile(&self, cmd: Cmd, chooser: &UnboundedSender<Chosen>) {
        let Some(id) = cmd.args.get("id").and_then(Value::as_str).map(String::from) else {
            return cmd
                .reply
                .err(CmdError::bad_request("id: a thing's id".into()));
        };
        let id = ScreenId(id);
        if self.connected.output(&id).is_none() {
            return cmd.reply.err(layout_error(LayoutError::UnknownThing));
        }
        let chooser = chooser.clone();
        self.ctx.spawn(async move {
            let path = profile_chosen().await;
            send_if_listening(&chooser, Chosen { cmd, id, path });
        });
    }

    pub(super) async fn profile_chosen(&mut self, chosen: Chosen) {
        let Chosen { cmd, id, path } = chosen;
        let path = match path {
            Ok(Some(path)) => path,
            Ok(None) => return cmd.reply.ok(json!({"path": null})),
            Err(error) => return cmd.reply.err(error),
        };
        let args = json!({"id": id.0, "path": path});
        let answer = match Change::asked("arrangement.profile", &args) {
            Ok(change) => self.changed(&change, Asked::OnThePage).await,
            Err(error) => Err(change_error(error)),
        };
        cmd.reply.send(answer.map(|()| json!({"path": path})));
    }
}

async fn profile_chosen() -> Result<Option<PathBuf>, CmdError> {
    let conn = zbus::Connection::session()
        .await
        .map_err(|error| failed(&error))?;
    let ask = Ask {
        title: PROFILE_TITLE,
        filter_name: PROFILE_FILTER,
        globs: &PROFILE_GLOBS,
        multiple: false,
        folder: None,
    };
    let chosen = file_chooser::files_chosen(&conn, &ask)
        .await
        .map_err(|error| failed(&error))?;
    Ok(chosen.into_iter().next())
}
