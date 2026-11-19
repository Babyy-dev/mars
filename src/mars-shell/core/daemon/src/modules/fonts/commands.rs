use serde_json::Value;

use super::font_kind::{FontKind, UnknownKind};
use super::installing::Wanted;
use super::runner::{Answer, Change, Runner};
use crate::mailbox::{Cmd, CmdError};
use crate::modules::theme::settings_file::FontChoice;

fn kind_arg(args: &Value) -> Result<FontKind, CmdError> {
    let word = args.get("kind").and_then(Value::as_str).unwrap_or_default();
    let kind: Result<FontKind, UnknownKind> = word.parse();
    kind.map_err(|unknown| CmdError::bad_request(unknown.to_string()))
}

impl Runner {
    pub(super) fn command(&mut self, cmd: Cmd) {
        match cmd.verb.as_str() {
            "fonts.set" => self.set(cmd),
            "fonts.choose" => self.choose(cmd),
            verb => {
                let error = CmdError::unknown(format!("no command {verb}"));
                cmd.reply.err(error);
            }
        }
    }

    fn set(&mut self, cmd: Cmd) {
        let wanted = self.ctx.acting().and_then(|()| self.set_wanted(&cmd.args));
        match wanted {
            Ok((kind, wanted)) => self.queued(Change {
                kind,
                wanted,
                answer: Answer::Done,
                reply: cmd.reply,
            }),
            Err(error) => cmd.reply.err(error),
        }
    }

    fn set_wanted(&self, args: &Value) -> Result<(FontKind, Wanted), CmdError> {
        let kind = kind_arg(args)?;
        let id = args
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| CmdError::bad_request("id: a font id from fonts.catalog".into()))?;
        let font = self
            .catalog
            .font(kind, id)
            .ok_or_else(|| CmdError::not_found(format!("no {kind} font {id}")))?;
        if self.catalog.default_font(kind) == Some(font) {
            return Ok((kind, Wanted::Default));
        }
        let wanted = Wanted::Listed {
            choice: FontChoice {
                id: font.id.clone(),
                family: font.family.clone(),
            },
            files: self.catalog.remote_files(font),
        };
        Ok((kind, wanted))
    }

    fn choose(&mut self, cmd: Cmd) {
        match self.ctx.acting().and_then(|()| kind_arg(&cmd.args)) {
            Ok(kind) => self.start_choosing(kind, cmd.reply),
            Err(error) => cmd.reply.err(error),
        }
    }
}
