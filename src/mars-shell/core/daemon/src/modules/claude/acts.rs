use std::mem;
use std::process::Command;

use serde_json::Value;
use serde_json::json;

use super::Watcher;
use super::files;
use super::jump;
use super::session::Session;
use super::session::Status;
use crate::mailbox::CmdError;
use crate::modules::hypr::socket;
use crate::util::spawn_detached;
use crate::util::xdg;

const CODE_PROGRAM: &str = "code";

impl Watcher {
    pub(super) async fn command(&mut self, verb: &str, args: &Value) -> Result<Value, CmdError> {
        match verb {
            "claude.jump" => self.jump(args).await,
            "claude.mark_seen" => self.mark_seen(args).await,
            "claude.later" => self.later(),
            "claude.lid_awake" => self.arm_lid(args).await,
            _ => Err(CmdError::unknown(format!("no command {verb}"))),
        }
    }

    async fn jump(&mut self, args: &Value) -> Result<Value, CmdError> {
        self.ctx.acting()?;
        let id = args
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| CmdError::bad_request("id: a session's id".into()))?;
        let Some(session) = self.list.iter().find(|s| s.id == id).cloned() else {
            return Ok(json!({"found": false}));
        };
        let Some(window) = self.window_of(&session).await else {
            return Ok(json!({"found": false}));
        };
        self.popup.went_to(&session);
        self.publish_popup();
        let focus = format!("hl.dsp.focus({{ window = 'address:{}' }})", window.address);
        if let Err(error) = socket::dispatch(&focus).await {
            log::warn!("focusing {}: {error}", window.address);
        }
        let reaches = jump::link_reaches(&window, &mars_core_proto::paths::runtime_dir());
        if session.in_vscode() && !session.id.is_empty() && reaches {
            let mut open = Command::new(CODE_PROGRAM);
            open.arg("--open-url").arg(jump::open_link(&session.id));
            if let Err(error) = spawn_detached(open) {
                log::warn!("starting {CODE_PROGRAM}: {error}");
            }
        }
        Ok(json!({"found": true}))
    }

    async fn window_of(&mut self, session: &Session) -> Option<jump::Window> {
        let session = session.clone();
        let projects = self.paths.projects.clone();
        let home = xdg::home().to_string_lossy().into_owned();
        let mut titles = mem::take(&mut self.titles);
        let remote = self.remotes.tail(&session.host, &session.id);
        let (titles, window) = tokio::task::spawn_blocking(move || {
            let title = titles.describe(&projects, &session, remote.as_ref()).title;
            let clients = socket::query_blocking("clients").unwrap_or(Value::Null);
            let window = jump::window_for(&session, &title, &clients, &home);
            (titles, window)
        })
        .await
        .ok()?;
        self.titles = titles;
        window
    }

    fn later(&mut self) -> Result<Value, CmdError> {
        self.ctx.acting()?;
        self.popup.later();
        self.publish_popup();
        Ok(json!({}))
    }

    async fn mark_seen(&mut self, args: &Value) -> Result<Value, CmdError> {
        self.ctx.acting()?;
        let ids: Vec<&str> = args
            .get("ids")
            .and_then(Value::as_array)
            .ok_or_else(|| CmdError::bad_request("ids: session ids".into()))?
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let looked_at: Vec<(String, f64)> = self
            .list
            .iter()
            .filter(|s| ids.contains(&s.id.as_str()) && s.status == Status::Idle)
            .filter(|s| self.seen.get(&s.id) != Some(&s.since))
            .map(|s| (s.id.clone(), s.since))
            .collect();
        if looked_at.is_empty() {
            return Ok(json!({}));
        }
        self.seen.extend(looked_at);
        let live: Vec<&str> = self.list.iter().map(|s| s.id.as_str()).collect();
        self.seen.retain(|id, _| live.contains(&id.as_str()));
        let (path, seen) = (self.paths.seen.clone(), self.seen.clone());
        let written = tokio::task::spawn_blocking(move || files::write_seen(&path, &seen)).await;
        for session in &mut self.list {
            session.unseen = super::unseen(session, &self.seen);
        }
        self.list.sort_by(Session::order);
        self.publish().await;
        match written {
            Ok(Ok(())) => Ok(json!({})),
            Ok(Err(error)) => Err(CmdError::new(
                "failed",
                format!("claude-seen.json: {error}"),
            )),
            Err(error) => Err(CmdError::new(
                "failed",
                format!("claude-seen.json: {error}"),
            )),
        }
    }

    async fn arm_lid(&mut self, args: &Value) -> Result<Value, CmdError> {
        self.ctx.acting()?;
        let on = args
            .get("on")
            .and_then(Value::as_bool)
            .ok_or_else(|| CmdError::bad_request("on: true or false".into()))?;
        self.awake
            .set_lid_awake(on)
            .map_err(|error| CmdError::new("failed", format!("lid-awake: {error}")))?;
        self.publish().await;
        Ok(json!({}))
    }
}
