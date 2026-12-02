use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::json;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;

use super::mars_theme;
use super::trial::SettingsFiles;
use crate::mailbox::{CmdError, Reply};
use crate::module::Ctx;
use crate::modules::wallpaper::following;

const SNAPSHOT_FILE: &str = "applying-settings.toml";

#[derive(Clone)]
pub(super) struct Applier {
    requests: mpsc::UnboundedSender<Option<Reply>>,
    busy: Arc<watch::Sender<bool>>,
}

impl Applier {
    pub(super) fn started(tasks: &mut JoinSet<()>, ctx: Ctx, source: Option<Arc<Path>>) -> Applier {
        let (requests, waiting) = mpsc::unbounded_channel();
        let busy = Arc::new(watch::Sender::new(false));
        let run = Run {
            files: SettingsFiles::of(&ctx.opts.dir),
            ctx,
            source,
        };
        tasks.spawn(applying(waiting, Arc::clone(&busy), run));
        Applier { requests, busy }
    }

    pub(super) fn request(&self, reply: Option<Reply>) {
        self.busy.send_replace(true);
        if let Err(refused) = self.requests.send(reply)
            && let Some(reply) = refused.0
        {
            reply.err(CmdError::unavailable("the theme is restarting".into()));
        }
    }

    pub(super) fn busy(&self) -> watch::Receiver<bool> {
        self.busy.subscribe()
    }
}

struct Run {
    ctx: Ctx,
    source: Option<Arc<Path>>,
    files: SettingsFiles,
}

async fn applying(
    mut requests: mpsc::UnboundedReceiver<Option<Reply>>,
    busy: Arc<watch::Sender<bool>>,
    run: Run,
) {
    while let Some(first) = requests.recv().await {
        let mut waiting = vec![first];
        while let Ok(later) = requests.try_recv() {
            waiting.push(later);
        }
        let outcome = applied_once(&run).await;
        if requests.is_empty() {
            busy.send_replace(false);
        }
        for reply in waiting.into_iter().flatten() {
            reply.send(outcome.clone().map(|()| json!({})));
        }
    }
}

async fn snapshot_taken(files: &SettingsFiles, snapshot: PathBuf) -> Result<PathBuf, CmdError> {
    let files = files.clone();
    tokio::task::spawn_blocking(move || {
        let in_effect = fs::read_to_string(files.in_effect()).unwrap_or_default();
        fs::write(&snapshot, in_effect).map(|()| snapshot)
    })
    .await
    .map_err(|error| CmdError::new("internal", error.to_string()))?
    .map_err(|error| CmdError::new("failed", error.to_string()))
}

async fn applied_once(run: &Run) -> Result<(), CmdError> {
    let followed =
        following::recoloured_to_scheme(&run.ctx.hub, run.source.as_deref(), &run.files).await;
    let snapshot = snapshot_taken(&run.files, run.ctx.opts.dir.join(SNAPSHOT_FILE)).await?;
    let applied = mars_theme::applied(&snapshot).await;
    if applied.is_ok() {
        run.ctx.hub.tell("portal", "portal.pulse", json!({}));
    }
    match followed {
        Ok(Some(replaced)) => {
            if applied.is_ok() {
                following::removed_if_unused(&run.files, &replaced).await;
            }
            run.ctx.hub.tell("wallpaper", "wallpaper.reread", json!({}));
        }
        Ok(None) => {}
        Err(error) => log::warn!("the wallpaper didn't follow the scheme: {}", error.msg),
    }
    applied
}
